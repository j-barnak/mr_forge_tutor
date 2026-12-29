//! Anki cards written as Markdown: parse, lint, and render.
//!
//! ```markdown
//! Deck: Crypto::Modes
//! Tags: crypto block-ciphers
//!
//! ## Front
//! Why must a CTR nonce never repeat under one key?
//!
//! ## Back
//! The keystream repeats, so XORing two ciphertexts cancels it.
//! ```
//!
//! A file holds any number of cards; each `## Front` starts one. `Deck:` and
//! `Tags:` lines apply to the cards after them until changed. Fenced code is
//! rendered with inline styles so it looks the same in every Anki client
//! without a custom note type.

use std::sync::LazyLock;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use regex::Regex;
use syntect::highlighting::{Theme, ThemeSet};
use syntect::html::highlighted_html_for_string;
use syntect::parsing::SyntaxSet;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEME: LazyLock<Theme> =
    LazyLock::new(|| ThemeSet::load_defaults().themes.remove("base16-ocean.dark").expect("bundled theme"));
static NOTE_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^<!--\s*anki:\s*(\d+)(?:\s+([0-9a-f]{8}))?\s*-->\s*$").unwrap());
static VETTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^<!--\s*vetted\s+\S+\s+([0-9a-f]{8})\s*-->\s*$").unwrap());
static REJECTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^<!--\s*rejected\s*-->\s*$").unwrap());
static QUOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^<!--\s*from:\s*(.*?)\s*-->\s*$").unwrap());
static HTML_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?[a-zA-Z][a-zA-Z0-9]*(\s[^<>]*)?>").unwrap());
static YES_NO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(is|are|was|were|does|do|did|can|could|will|would|should|has|have|had|must)\b").unwrap()
});

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Card {
    pub deck: String,
    pub tags: Vec<String>,
    /// The drill card this was made from, e.g. `ostep-36/D4`.
    pub source: Option<String>,
    pub front: String,
    pub back: String,
    /// 1-based line of `## Front`; 0 if the heading is missing.
    pub front_line: usize,
    pub back_line: usize,
    /// 1-based line just past the card's last line.
    pub end_line: usize,
    /// Set once the card has been sent; a resend updates that note.
    pub note_id: Option<i64>,
    /// Fingerprint of the card as it was when it was sent. `None` on a card sent before fingerprints existed.
    pub sent_as: Option<String>,
    /// Fingerprint of the card as it was when the learner vetted it.
    pub vetted_as: Option<String>,
    pub rejected: bool,
    /// The line of the chapter text the tutor based its suggestion on.
    pub quote: Option<String>,
}

/// Where a card stands on its way to Anki. Listed in the order they are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardState {
    /// Complete, and changed since it was last vetted (or never vetted).
    ToVet,
    /// A side is still empty.
    Draft,
    /// Read and approved as it stands; may be sent.
    Vetted,
    /// In Anki exactly as it stands.
    Sent,
    /// Kept in the file, never sent.
    Rejected,
}

impl CardState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ToVet => "to vet",
            Self::Draft => "draft",
            Self::Vetted => "vetted",
            Self::Sent => "sent",
            Self::Rejected => "rejected",
        }
    }
}

/// A gap to fill in: `{{c1::the word}}`, or `{{c1::the word::a hint}}`.
static CLOZE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"\{\{c[1-9][0-9]?::[^{}]+\}\}").unwrap());

/// Whether a Front is a cloze: a sentence with one or more gaps, sent as Anki's Cloze note.
pub fn is_cloze(front: &str) -> bool {
    CLOZE.is_match(front)
}

/// A cloze as it is asked: every gap shown as `[...]`, or as its hint.
pub fn cloze_asked(front: &str) -> String {
    CLOZE
        .replace_all(front, |m: &regex::Captures| {
            let inner = &m[0][2..m[0].len() - 2];
            let hint = inner.splitn(3, "::").nth(2);
            format!("[{}]", hint.unwrap_or("..."))
        })
        .into_owned()
}

/// A cloze with its gaps filled in.
pub fn cloze_filled(front: &str) -> String {
    CLOZE.replace_all(front, |m: &regex::Captures| m[0][2..m[0].len() - 2].split("::").nth(1).unwrap_or("").to_string()).into_owned()
}

impl Card {
    /// A sentence with gaps: its Back is only an extra note, and may be empty.
    pub fn is_cloze(&self) -> bool {
        is_cloze(&self.front)
    }

    /// A short fingerprint of everything that reaches Anki. Any edit changes it.
    pub fn fingerprint(&self) -> String {
        // FNV-1a: stable across machines and versions, which a std hasher is not.
        let mut h: u32 = 0x811c_9dc5;
        let mut tags = self.tags.clone();
        tags.sort();
        for part in [self.front.trim(), self.back.trim(), self.deck.trim(), &tags.join(" ")] {
            for b in part.bytes().chain([0u8]) {
                h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
            }
        }
        format!("{h:08x}")
    }

    pub fn state(&self) -> CardState {
        let now = self.fingerprint();
        let unchanged_since_sent = self.note_id.is_some() && self.sent_as.as_ref().is_none_or(|s| *s == now);
        if unchanged_since_sent {
            CardState::Sent
        } else if self.front.trim().is_empty() || (self.back.trim().is_empty() && !self.is_cloze()) {
            CardState::Draft
        } else if self.vetted_as.as_deref() == Some(now.as_str()) {
            CardState::Vetted
        } else if self.rejected {
            CardState::Rejected
        } else {
            CardState::ToVet
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    /// Blocks sending.
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// 1-based line in the file.
    pub line: usize,
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
}

fn fence_marker(line: &str) -> Option<(&str, &str)> {
    let t = line.trim_start();
    for marker in ["```", "~~~"] {
        if let Some(rest) = t.strip_prefix(marker) {
            return Some((marker, rest.trim()));
        }
    }
    None
}

/// Split a cards file into cards. Never fails: problems are reported by [`lint`].
pub fn parse(text: &str) -> Vec<Card> {
    #[derive(PartialEq)]
    enum At {
        Header,
        Front,
        Back,
    }
    let mut cards: Vec<Card> = Vec::new();
    let (mut deck, mut tags, mut source) = (String::new(), Vec::<String>::new(), None::<String>);
    let mut at = At::Header;
    let mut fence: Option<String> = None;
    let mut cur: Option<Card> = None;
    let lines: Vec<&str> = text.lines().collect();
    let finish = |cur: &mut Option<Card>, cards: &mut Vec<Card>, end: usize| {
        if let Some(mut c) = cur.take() {
            c.front = c.front.trim().to_string();
            c.back = c.back.trim().to_string();
            c.end_line = end;
            cards.push(c);
        }
    };
    for (i, line) in lines.iter().enumerate() {
        let n = i + 1;
        if let Some(open) = &fence {
            if fence_marker(line).is_some_and(|(m, rest)| m == open && rest.is_empty()) {
                fence = None;
            }
        } else if let Some((m, _)) = fence_marker(line) {
            fence = Some(m.to_string());
        } else {
            // Structure is only recognised outside code fences.
            let heading = line.trim_end().to_lowercase();
            if heading == "## front" {
                finish(&mut cur, &mut cards, n);
                cur = Some(Card { deck: deck.clone(), tags: tags.clone(), source: source.take(), front_line: n, ..Default::default() });
                at = At::Front;
                continue;
            }
            if heading == "## back" {
                let card = cur.get_or_insert_with(|| Card { deck: deck.clone(), tags: tags.clone(), ..Default::default() });
                if card.back_line == 0 {
                    card.back_line = n;
                    at = At::Back;
                    continue;
                }
            }
            if at != At::Front {
                let field = |name: &str| line.strip_prefix(name).map(|r| r.trim().to_string());
                if let Some(v) = field("Deck:") {
                    finish(&mut cur, &mut cards, n);
                    deck = v;
                    at = At::Header;
                    continue;
                }
                if let Some(v) = field("Tags:") {
                    finish(&mut cur, &mut cards, n);
                    tags = v.split([' ', ',']).map(|t| t.trim().trim_start_matches('#').to_string()).filter(|t| !t.is_empty()).collect();
                    at = At::Header;
                    continue;
                }
                if let Some(v) = field("Source:") {
                    finish(&mut cur, &mut cards, n);
                    source = (!v.is_empty()).then_some(v);
                    at = At::Header;
                    continue;
                }
                if line.trim() == "---" {
                    finish(&mut cur, &mut cards, n);
                    at = At::Header;
                    continue;
                }
                if let (Some(c), Some(card)) = (NOTE_ID.captures(line), cur.as_mut()) {
                    card.note_id = c[1].parse().ok();
                    card.sent_as = c.get(2).map(|m| m.as_str().to_string());
                    continue;
                }
                if let (Some(c), Some(card)) = (VETTED.captures(line), cur.as_mut()) {
                    card.vetted_as = Some(c[1].to_string());
                    continue;
                }
                if let (true, Some(card)) = (REJECTED.is_match(line), cur.as_mut()) {
                    card.rejected = true;
                    continue;
                }
                if let (Some(c), Some(card)) = (QUOTE.captures(line), cur.as_mut()) {
                    card.quote = Some(c[1].to_string());
                    continue;
                }
            }
        }
        if let Some(card) = cur.as_mut() {
            let side = if at == At::Front { &mut card.front } else { &mut card.back };
            if at != At::Header {
                side.push_str(line);
                side.push('\n');
            }
        }
    }
    finish(&mut cur, &mut cards, lines.len() + 1);
    cards
}

/// Prose words outside code fences.
fn prose(text: &str) -> String {
    let mut out = String::new();
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        match (fence, fence_marker(line)) {
            (Some(open), Some((m, rest))) if m == open && rest.is_empty() => fence = None,
            (None, Some((m, _))) => fence = Some(m),
            (None, None) => {
                out.push_str(line);
                out.push('\n');
            }
            _ => {}
        }
    }
    out
}

fn lint_side(card_line: usize, text: &str, side: &str, max_code: usize, out: &mut Vec<Diagnostic>) {
    let mut open: Option<(&str, usize, usize)> = None; // marker, line, code lines
    for (i, line) in text.lines().enumerate() {
        let n = card_line + 1 + i;
        match (&mut open, fence_marker(line)) {
            (Some((m, start, count)), Some((marker, rest))) if marker == *m && rest.is_empty() => {
                if *count > max_code {
                    out.push(Diagnostic {
                        line: *start,
                        severity: Severity::Warning,
                        code: "code-long",
                        message: format!("{count} lines of code on the {side}; keep it to {max_code} so the card tests one idea"),
                    });
                }
                open = None;
            }
            (Some((_, _, count)), _) => *count += 1,
            (None, Some((marker, lang))) => {
                let lang = lang.split_whitespace().next().unwrap_or("");
                if lang.is_empty() {
                    out.push(Diagnostic {
                        line: n,
                        severity: Severity::Warning,
                        code: "fence-no-lang",
                        message: "code fence has no language, so it will not be highlighted (e.g. ```rust)".into(),
                    });
                } else if SYNTAXES.find_syntax_by_token(lang).is_none() {
                    out.push(Diagnostic {
                        line: n,
                        severity: Severity::Warning,
                        code: "fence-unknown-lang",
                        message: format!("no highlighter for `{lang}`; it will render as plain code"),
                    });
                }
                open = Some((marker, n, 0));
            }
            (None, None) => {
                if let Some(m) = HTML_TAG.find(line) {
                    // Inline code may legitimately contain angle brackets.
                    let before = &line[..m.start()];
                    if before.matches('`').count() % 2 == 0 {
                        out.push(Diagnostic {
                            line: n,
                            // A card is plain words and code: markup of its own is not sent.
                            severity: Severity::Error,
                            code: "raw-html",
                            message: format!("raw HTML `{}` is not sent to Anki; put it in backticks to show it as text", m.as_str()),
                        });
                    }
                }
            }
        }
    }
    if let Some((_, start, _)) = open {
        out.push(Diagnostic {
            line: start,
            severity: Severity::Error,
            code: "fence-unclosed",
            message: "code fence is never closed".into(),
        });
    }
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Check every card in a file. Errors block sending; warnings can be overridden.
pub fn lint(text: &str) -> Vec<Diagnostic> {
    let cards = parse(text);
    let mut out = Vec::new();
    let mut d = |line: usize, severity, code, message: String| out.push(Diagnostic { line: line.max(1), severity, code, message });
    if cards.is_empty() && !text.trim().is_empty() {
        d(1, Severity::Error, "no-card", "no card found: a card needs a `## Front` and a `## Back` heading".into());
    }
    let mut fronts: Vec<(String, usize)> = Vec::new();
    for card in &cards {
        let at = card.front_line.max(card.back_line);
        if card.front_line == 0 {
            d(card.back_line, Severity::Error, "front-missing", "`## Back` without a `## Front` before it".into());
        } else if card.front.is_empty() {
            d(card.front_line, Severity::Error, "front-empty", "Front is empty".into());
        }
        // A cloze is a sentence with gaps: its Back is an extra note and may be left out.
        if card.is_cloze() {
            let gaps = CLOZE.find_iter(&card.front).count();
            if card.front.matches("{{c").count() != gaps {
                d(card.front_line, Severity::Error, "cloze-broken", "a gap is not closed or is empty: write it as `{{c1::the word}}`".into());
            }
            let filled = words(&prose(&cloze_filled(&card.front)));
            let hidden: usize = CLOZE.find_iter(&card.front).map(|m| words(&cloze_filled(m.as_str())).len()).sum();
            if hidden > 4 || hidden * 2 > filled.len().max(1) {
                d(card.front_line, Severity::Warning, "cloze-wide", "the gaps hide most of the sentence; a cloze is for an exact term, value or name, so ask the rest as a question".into());
            }
            if gaps > 3 {
                d(card.front_line, Severity::Warning, "cloze-many", format!("{gaps} gaps in one card; one or two is what gets recalled"));
            }
            if card.tags.is_empty() && card.source.is_none() {
                d(card.front_line, Severity::Info, "no-tags", "no tags: add a `Tags:` line so the card can be found again".into());
            }
            continue;
        }
        if card.front.contains("{{c") {
            d(card.front_line, Severity::Error, "cloze-broken", "this looks like a cloze, and no gap in it is complete: write it as `{{c1::the word}}`".into());
        }
        if card.back_line == 0 {
            d(at, Severity::Error, "back-missing", "card has no `## Back`".into());
        } else if card.back.is_empty() {
            d(card.back_line, Severity::Error, "back-empty", "Back is empty".into());
        }
        if card.front.is_empty() || card.back.is_empty() {
            continue;
        }
        let front_prose = prose(&card.front);
        let back_prose = prose(&card.back);
        let (fw, bw) = (words(&front_prose), words(&back_prose));
        let has_code = card.front.contains("```") || card.front.contains("~~~");

        let questions = front_prose.matches('?').count();
        if questions > 1 {
            d(card.front_line, Severity::Warning, "multi-question", format!("Front asks {questions} questions; one card should test one thing, so split it"));
        }
        if questions == 0 && fw.len() <= 3 && !has_code {
            d(card.front_line, Severity::Warning, "bare-term", "Front is a bare term, not a question; ask what you want to recall about it".into());
        }
        if YES_NO.is_match(front_prose.trim()) && questions <= 1 {
            d(card.front_line, Severity::Warning, "yes-no", "yes/no question: a guess is right half the time; ask why, how or what instead".into());
        }
        // A short Back that already appears in the Front gives the answer away.
        if (1..=5).contains(&bw.len()) {
            let needle = bw.join(" ");
            if fw.join(" ").contains(&needle) && needle.len() >= 4 {
                d(card.front_line, Severity::Warning, "answer-leak", format!("the answer \"{}\" appears in the Front", back_prose.trim()));
            }
        }
        if bw.len() > 40 {
            d(card.back_line, Severity::Warning, "back-long", format!("Back has {} words of prose; over 40 is usually more than one fact, so split it", bw.len()));
        }
        let items = back_prose
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                t.starts_with("- ") || t.starts_with("* ") || t.split_once(". ").is_some_and(|(n, _)| n.parse::<u32>().is_ok())
            })
            .count();
        if items > 3 {
            d(card.back_line, Severity::Warning, "enumeration", format!("Back lists {items} items; lists are recalled poorly as one card, so make one card per item"));
        }
        if card.tags.is_empty() && card.source.is_none() {
            d(card.front_line, Severity::Info, "no-tags", "no tags: add a `Tags:` line so the card can be found again".into());
        }
        let norm = fw.join(" ");
        if let Some((_, first)) = fronts.iter().find(|(f, _)| *f == norm) {
            d(card.front_line, Severity::Warning, "duplicate", format!("same Front as the card on line {first}"));
        }
        fronts.push((norm, card.front_line));
    }
    for card in &cards {
        if card.front_line > 0 {
            lint_side(card.front_line, &card_raw(text, card.front_line, card.back_line.max(card.front_line), card.end_line), "Front", 6, &mut out);
        }
        if card.back_line > 0 {
            lint_side(card.back_line, &card_raw(text, card.back_line, 0, card.end_line), "Back", 12, &mut out);
        }
    }
    out.sort_by_key(|d| (d.line, std::cmp::Reverse(d.severity)));
    out
}

/// Raw lines of one side, untrimmed, so diagnostics land on the right line.
fn card_raw(text: &str, heading: usize, next_heading: usize, end: usize) -> String {
    let stop = if next_heading > heading { next_heading } else { end };
    text.lines().skip(heading).take(stop.saturating_sub(heading + 1)).collect::<Vec<_>>().join("\n")
}

pub fn has_errors(diags: &[Diagnostic]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

const CODE_BLOCK_STYLE: &str = "background:#2b303b;color:#c0c5ce;padding:10px 12px;border-radius:6px;\
font-family:'JetBrains Mono','Fira Code',Menlo,Consolas,monospace;font-size:0.85em;line-height:1.45;\
text-align:left;white-space:pre;overflow-x:auto;margin:0.6em 0;";
const INLINE_CODE_STYLE: &str = "background:rgba(127,127,127,0.22);padding:0.1em 0.35em;border-radius:4px;\
font-family:'JetBrains Mono','Fira Code',Menlo,Consolas,monospace;font-size:0.88em;";

fn highlight(code: &str, lang: &str) -> String {
    let syntax = lang.split_whitespace().next().and_then(|l| SYNTAXES.find_syntax_by_token(l));
    let inner = syntax
        // One line break after the last line and no more, so what trails the code is known exactly.
        .and_then(|syntax| highlighted_html_for_string(&format!("{}\n", code.trim_end()), &SYNTAXES, syntax, &THEME).ok())
        .and_then(|html| {
            // Keep syntect's coloured spans, replace its <pre> with our own styling.
            let start = html.find('>')? + 1;
            let end = html.rfind("</pre>")?;
            // The code exactly as written: only what trails the last line goes. A blank first
            // line or the first line's indent is part of the code.
            // The highlighter opens with a line break of its own, and ends the last line inside its span.
            let whole = &html[start..end];
            let own = whole.strip_prefix('\n').unwrap_or(whole).trim_end();
            Some(own.strip_suffix("</span>").map_or_else(|| own.to_string(), |rest| format!("{}</span>", rest.trim_end())))
        })
        .unwrap_or_else(|| escape(code.trim_end()));
    // A line break straight after an opening tag is one a browser may swallow: written as an entity it always shows.
    let inner = inner.strip_prefix('\n').map(|rest| format!("&#10;{rest}")).unwrap_or(inner);
    format!("<pre style=\"{CODE_BLOCK_STYLE}\"><code>{inner}</code></pre>")
}

/// Markdown to the exact HTML that is stored in the Anki note field.
pub fn render(markdown: &str) -> String {
    render_with(markdown, true)
}

/// Markdown from an untrusted writer (the model) to HTML: raw HTML is shown as
/// text, and links and images are reduced to their text.
pub fn render_untrusted(markdown: &str) -> String {
    render_with(markdown, false)
}

fn render_with(markdown: &str, trusted: bool) -> String {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut events: Vec<Event> = Vec::new();
    let mut code: Option<(String, String)> = None; // language, body
    for ev in Parser::new_ext(markdown, opts) {
        match ev {
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(l) => l.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                code = Some((lang, String::new()));
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((lang, body)) = code.take() {
                    events.push(Event::Html(highlight(&body, &lang).into()));
                }
            }
            Event::Text(t) if code.is_some() => {
                if let Some((_, body)) = code.as_mut() {
                    body.push_str(&t);
                }
            }
            Event::Code(t) => {
                events.push(Event::InlineHtml(format!("<code style=\"{INLINE_CODE_STYLE}\">{}</code>", escape(&t)).into()));
            }
            Event::Html(t) | Event::InlineHtml(t) if !trusted => events.push(Event::Text(t)),
            Event::Start(Tag::Link { .. } | Tag::Image { .. }) | Event::End(TagEnd::Link | TagEnd::Image) if !trusted => {}
            other => events.push(other),
        }
    }
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, events.into_iter());
    format!("<div style=\"text-align:left;line-height:1.5;\">{}</div>", body.trim_end())
}

/// Set, replace or remove (`None`) one marker line of a card. Markers sit
/// under the card's last content line and are never part of the Back.
fn set_marker(text: &str, card: &Card, kind: &Regex, line: Option<String>) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let (from, to) = (card.back_line.min(lines.len()), (card.end_line - 1).min(lines.len()));
    match ((from..to).find(|i| kind.is_match(&lines[*i])), line) {
        (Some(i), Some(new)) => lines[i] = new,
        (Some(i), None) => {
            lines.remove(i);
        }
        (None, Some(new)) => {
            let mut at = to;
            while at > from && lines[at - 1].trim().is_empty() {
                at -= 1;
            }
            lines.insert(at, new);
        }
        (None, None) => {}
    }
    lines.join("\n") + "\n"
}

/// The card as it stands in `text` now (its lines may have moved after an earlier stamp).
fn again(text: &str, card: &Card) -> Option<Card> {
    parse(text).into_iter().find(|c| c.front_line == card.front_line)
}

/// Mark a card as sent, exactly as it stands, by writing its note id under it.
pub fn stamp_note_id(text: &str, card: &Card, note_id: i64) -> String {
    set_marker(text, card, &NOTE_ID, Some(format!("<!-- anki: {note_id} {} -->", card.fingerprint())))
}

/// Mark a card as read and approved as it stands. An edit afterwards undoes it.
pub fn stamp_vetted(text: &str, card: &Card, day: &str) -> String {
    let text = set_marker(text, card, &REJECTED, None);
    let card = again(&text, card).unwrap_or_else(|| card.clone());
    set_marker(&text, &card, &VETTED, Some(format!("<!-- vetted {day} {} -->", card.fingerprint())))
}

/// Keep a card in the file but never send it.
pub fn stamp_rejected(text: &str, card: &Card) -> String {
    let text = set_marker(text, card, &VETTED, None);
    let card = again(&text, card).unwrap_or_else(|| card.clone());
    set_marker(&text, &card, &REJECTED, Some("<!-- rejected -->".to_string()))
}

/// Record the line of the chapter text a suggestion was based on.
pub fn stamp_quote(text: &str, card: &Card, quote: &str) -> String {
    let clean = quote.replace("-->", "").split_whitespace().collect::<Vec<_>>().join(" ");
    set_marker(text, card, &QUOTE, (!clean.is_empty()).then(|| format!("<!-- from: {clean} -->")))
}

/// Replace one side of a card (`front` or not) with new text, leaving the rest of the file alone.
pub fn with_side(text: &str, card: &Card, front: bool, new: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let (from, to) = if front { (card.front_line, card.back_line.saturating_sub(1)) } else { (card.back_line, card.end_line.saturating_sub(1)) };
    let (from, to) = (from.min(lines.len()), to.min(lines.len()).max(from.min(lines.len())));
    // Marker lines of the card stay where they are, after the new text.
    let markers: Vec<&str> = lines[from..to].iter().copied().filter(|l| [&*NOTE_ID, &*VETTED, &*REJECTED, &*QUOTE].iter().any(|r| r.is_match(l))).collect();
    let mut out: Vec<String> = lines[..from].iter().map(std::string::ToString::to_string).collect();
    out.push(String::new());
    out.extend(new.trim().lines().map(str::to_string));
    out.extend(markers.iter().map(std::string::ToString::to_string));
    out.push(String::new());
    out.extend(lines[to..].iter().map(std::string::ToString::to_string));
    out.join("\n").trim_end().to_string() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_with_gaps_is_a_cloze_and_needs_no_back() {
        let text = "Deck: D\nTags: x86\n\n## Front\n\nThe return value is in {{c1::rax}}, the first argument in {{c2::rdi::a register}}, by the System V convention.\n\n## Back\n";
        let cards = parse(text);
        assert_eq!(cards.len(), 1);
        assert!(cards[0].is_cloze());
        assert_eq!(cards[0].state(), CardState::ToVet, "complete without a Back");
        assert!(!lint(text).iter().any(|d| d.severity == Severity::Error), "{:?}", lint(text));
        assert_eq!(cloze_asked(&cards[0].front), "The return value is in [...], the first argument in [a register], by the System V convention.");
        assert_eq!(cloze_filled(&cards[0].front), "The return value is in rax, the first argument in rdi, by the System V convention.");
        // An ordinary card still needs its Back.
        let plain = "## Front\n\nWhere is the return value?\n\n## Back\n";
        assert_eq!(parse(plain)[0].state(), CardState::Draft);
        assert!(lint(plain).iter().any(|d| d.code == "back-empty"));
    }

    #[test]
    fn what_goes_to_anki_keeps_every_gap_whole() {
        // In a sentence, in inline code and in a fenced block with colours: Anki must find `{{c1::…}}` as written.
        for front in [
            "The return value is in {{c1::rax}}.",
            "The call is `mov {{c1::rax}}, 1` here.",
            "Fill it in:\n\n```c\nint x = {{c1::sizeof}}(int);\n```",
            "Fill it in:\n\n```rust\nlet v = {{c1::Vec}}::new(); // {{c2::empty::a word}}\n```",
            "**{{c1::Paging}}** uses fixed sizes; *{{c2::segmentation}}* does not.",
        ] {
            let html = render(front);
            for gap in CLOZE.find_iter(front) {
                assert!(html.contains(gap.as_str()), "{front:?}: markup inside {:?} in {html:?}", gap.as_str());
            }
        }
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(400))]
        /// Any sentence with gaps: asked, no answer shows; filled, every answer does; neither keeps a brace.
        #[test]
        fn any_cloze_is_asked_without_its_answers_and_filled_with_them(
            parts in proptest::collection::vec(("[a-z]{1,8}( [a-z]{1,8}){0,3}", "[A-Z]{2,9}", proptest::option::of("[0-9]{2,5}"), 1..9u8), 1..6),
        ) {
            use std::fmt::Write as _;
            let mut front = String::new();
            for (words, answer, hint, n) in &parts {
                front.push_str(words);
                front.push(' ');
                let _ = match hint {
                    Some(h) => write!(front, "{{{{c{n}::{answer}::{h}}}}} "),
                    None => write!(front, "{{{{c{n}::{answer}}}}} "),
                };
            }
            proptest::prop_assert!(is_cloze(&front));
            let (asked, filled) = (cloze_asked(&front), cloze_filled(&front));
            proptest::prop_assert!(!asked.contains('{') && !filled.contains('{') && !filled.contains("::"), "{asked:?} {filled:?}");
            for (words, answer, hint, _) in &parts {
                proptest::prop_assert!(!asked.contains(answer.as_str()), "{asked:?} shows {answer}");
                proptest::prop_assert!(filled.contains(answer.as_str()));
                proptest::prop_assert!(asked.contains(words.as_str()) && filled.contains(words.as_str()));
                if let Some(h) = hint {
                    let shown = format!("[{h}]");
                    proptest::prop_assert!(asked.contains(&shown));
                    proptest::prop_assert!(!filled.contains(h.as_str()) || words.contains(h.as_str()));
                }
            }
            let text = format!("Tags: t\n\n## Front\n\n{front}\n\n## Back\n");
            proptest::prop_assert!(parse(&text)[0].is_cloze());
            proptest::prop_assert_eq!(parse(&text)[0].state(), CardState::ToVet);
            proptest::prop_assert!(!lint(&text).iter().any(|d| d.code == "back-empty" || d.code == "cloze-broken"));
        }
    }

    #[test]
    fn a_broken_or_greedy_cloze_is_said() {
        let codes = |front: &str| lint(&format!("Tags: t\n\n## Front\n\n{front}\n\n## Back\n\nextra\n")).into_iter().map(|d| d.code).collect::<Vec<_>>();
        assert!(codes("The value is in {{c1::rax").contains(&"cloze-broken"));
        assert!(codes("The value is in {{c1::}} here").contains(&"cloze-broken"));
        assert!(codes("The value is in {{c1::rax}} and {{c2::rdi").contains(&"cloze-broken"));
        assert!(codes("{{c1::The whole sentence is hidden away here}}").contains(&"cloze-wide"));
        assert!(codes("In {{c1::a}} then {{c2::b}} then {{c3::c}} then {{c4::d}} we go on and on with many more words").contains(&"cloze-many"));
        assert_eq!(codes("The return value of a function is held in {{c1::rax}} on return."), Vec::<&str>::new());
    }

    #[test]
    fn a_card_is_vetted_as_it_stands_and_an_edit_undoes_it() {
        let text = "Deck: D\nTags: a\n\n## Front\n\nWhat is a bus?\n\n## Back\n\n";
        let card = |t: &str| parse(t).remove(0);
        assert_eq!(card(text).state(), CardState::Draft);
        let full = format!("{text}Shared wires.\n");
        assert_eq!(card(&full).state(), CardState::ToVet);

        let vetted = stamp_vetted(&full, &card(&full), "2026-12-20");
        assert_eq!(card(&vetted).state(), CardState::Vetted);
        assert_eq!(card(&vetted).back, "Shared wires.", "the stamp is not part of the Back");
        assert_eq!(stamp_vetted(&vetted, &card(&vetted), "2026-12-20"), vetted, "vetting twice changes nothing");

        // Any edit (text, deck or tags) needs vetting again.
        for edited in [vetted.replace("Shared wires.", "Shared wires between devices."), vetted.replace("Deck: D", "Deck: E"), vetted.replace("Tags: a", "Tags: a b")] {
            assert_eq!(card(&edited).state(), CardState::ToVet);
        }

        let sent = stamp_note_id(&vetted, &card(&vetted), 42);
        assert_eq!((card(&sent).state(), card(&sent).note_id), (CardState::Sent, Some(42)));
        let changed = sent.replace("Shared wires.", "A shared set of wires.");
        assert_eq!(card(&changed).state(), CardState::ToVet, "a sent card that was edited is vetted again before it is resent");
        let revetted = stamp_vetted(&changed, &card(&changed), "2026-12-21");
        assert_eq!((card(&revetted).state(), card(&revetted).note_id), (CardState::Vetted, Some(42)));
        let resent = stamp_note_id(&revetted, &card(&revetted), 42);
        assert_eq!(card(&resent).state(), CardState::Sent);

        // Rejected stays in the file and is never ready to send; vetting it later lifts that.
        let rejected = stamp_rejected(&vetted, &card(&vetted));
        assert_eq!(card(&rejected).state(), CardState::Rejected);
        assert_eq!(card(&stamp_vetted(&rejected, &card(&rejected), "2026-12-22")).state(), CardState::Vetted);

        // A card sent before fingerprints existed counts as sent.
        assert_eq!(card(&format!("{full}<!-- anki: 7 -->\n")).state(), CardState::Sent);
    }

    #[test]
    fn a_suggested_side_replaces_only_that_side() {
        let text = "## Front\n\nbus?\n\n## Back\n\nold\n<!-- anki: 7 -->\n\n---\n\n## Front\n\nsecond\n\n## Back\n\nb2\n";
        let cards = parse(text);
        let out = with_side(text, &cards[0], false, "New back.\n\n```c\nint x;\n```");
        let after = parse(&out);
        assert_eq!((after[0].front.as_str(), after[0].back.as_str(), after[0].note_id), ("bus?", "New back.\n\n```c\nint x;\n```", Some(7)));
        assert_eq!((after[1].front.as_str(), after[1].back.as_str()), ("second", "b2"));
        let out = with_side(&out, &parse(&out)[0], true, "What is a bus?");
        let after = parse(&out);
        assert_eq!((after[0].front.as_str(), after[0].back.as_str(), after.len()), ("What is a bus?", "New back.\n\n```c\nint x;\n```", 2));
        let quoted = stamp_quote(&out, &after[0], "A bus is a shared\n set of wires -->");
        assert_eq!(parse(&quoted)[0].quote.as_deref(), Some("A bus is a shared set of wires"));
        assert_eq!(parse(&quoted)[0].back, after[0].back);
    }

    #[test]
    fn untrusted_markdown_cannot_inject_markup() {
        let html = render_untrusted("hi <img src=x onerror=alert(1)> [x](javascript:alert(1))\n\n<script>bad()</script>\n\n```rust\nlet a = 1;\n```");
        assert!(!html.contains("<img") && !html.contains("<script") && !html.contains("javascript:"), "{html}");
        assert!(html.contains("&lt;script&gt;") && html.contains("<pre"));
    }

    const TWO: &str = "Deck: Crypto::Modes\nTags: crypto, modes\n\n## Front\nWhy must a CTR nonce never repeat under one key?\n\n## Back\nThe keystream repeats, so XOR of two ciphertexts cancels it.\n\n## Front\nWhat does this print?\n\n```rust\nfn main() {\n    // ## Back is not a heading here\n    println!(\"{}\", 1 + 1);\n}\n```\n\n## Back\n`2`\n<!-- anki: 1700000000001 -->\n";

    #[test]
    fn parses_cards_headers_code_and_note_ids() {
        let cards = parse(TWO);
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].deck, "Crypto::Modes");
        assert_eq!(cards[0].tags, vec!["crypto", "modes"]);
        assert_eq!(cards[0].front, "Why must a CTR nonce never repeat under one key?");
        assert_eq!((cards[0].front_line, cards[0].back_line), (4, 7));
        assert_eq!(cards[1].deck, "Crypto::Modes", "deck carries to the next card");
        assert!(cards[1].front.contains("// ## Back is not a heading here"));
        assert_eq!(cards[1].back, "`2`");
        assert_eq!(cards[1].note_id, Some(1_700_000_000_001));
        assert_eq!(cards[0].note_id, None);
    }

    #[test]
    fn clean_cards_have_no_diagnostics() {
        assert_eq!(lint(TWO), vec![]);
    }

    fn codes(text: &str) -> Vec<(&'static str, usize)> {
        lint(text).into_iter().map(|d| (d.code, d.line)).collect()
    }

    #[test]
    fn structural_errors_block() {
        assert_eq!(codes("## Front\nQ?\n"), vec![("back-missing", 1)]);
        assert_eq!(codes("Tags: a\n## Front\n\n## Back\nA\n"), vec![("front-empty", 2)]);
        assert_eq!(codes("Tags: a\n## Front\nWhat is x?\n## Back\n\n"), vec![("back-empty", 4)]);
        assert_eq!(codes("## Back\nA\n"), vec![("front-missing", 1)]);
        assert_eq!(codes("just notes\n"), vec![("no-card", 1)]);
        let unclosed = "Tags: a\n## Front\nWhat prints?\n```rust\nfn main() {}\n## Back\n2\n";
        let diags = lint(unclosed);
        assert!(has_errors(&diags));
        assert!(diags.iter().any(|d| d.code == "fence-unclosed" && d.line == 4), "{diags:?}");
    }

    #[test]
    fn quality_warnings() {
        let c = |front: &str, back: &str| format!("Tags: t\n## Front\n{front}\n## Back\n{back}\n");
        assert_eq!(codes(&c("Is CTR a stream mode?", "Yes it is one")), vec![("yes-no", 2)]);
        assert_eq!(codes(&c("What is ECB? Why is it weak?", "Each block alone.")), vec![("multi-question", 2)]);
        assert_eq!(codes(&c("Mutex", "A lock that one thread holds.")), vec![("bare-term", 2)]);
        assert_eq!(codes(&c("What does the page allocator allocate?", "page allocator")), vec![("answer-leak", 2)]);
        assert_eq!(codes(&c("Name the modes?", "- ECB\n- CBC\n- CTR\n- GCM")), vec![("enumeration", 4)]);
        let long = "word ".repeat(41);
        assert_eq!(codes(&c("What is it?", &long)), vec![("back-long", 4)]);
        assert_eq!(codes(&c("What tag makes text bold?", "Use <b>this</b> tag")), vec![("raw-html", 5)]);
        assert_eq!(codes(&c("What tag makes text bold?", "The `<b>` tag")), vec![]);
        assert_eq!(codes(&c("What prints?\n```\nx\n```", "x")), vec![("fence-no-lang", 4)]);
        assert_eq!(codes(&c("What prints?\n```klingon\nx\n```", "x")), vec![("fence-unknown-lang", 4)]);
        let code = format!("What prints?\n```rust\n{}```", "let x = 1;\n".repeat(7));
        assert_eq!(codes(&c(&code, "1")), vec![("code-long", 4)]);
        assert_eq!(codes("## Front\nWhat is x?\n## Back\ny\n"), vec![("no-tags", 1)]);
        let dup = format!("{}{}", c("What is x?", "y"), "## Front\nWhat is X?\n## Back\nz\n");
        assert_eq!(codes(&dup), vec![("duplicate", 6)]);
    }

    #[test]
    fn renders_highlighted_code_with_inline_styles() {
        let html = render("Why is `x` moved?\n\n```rust\nfn main() { let s = String::new(); }\n```\n");
        assert!(html.starts_with("<div style=\"text-align:left"));
        assert!(html.contains("<code style=\"background:rgba"), "inline code styled: {html}");
        assert!(html.contains("<pre style=\"background:#2b303b"));
        assert!(html.contains("<span style=\"color:#"), "syntax colours are inline: {html}");
        assert!(html.contains("String"));
        assert!(!html.contains("class="), "no CSS classes that Anki would not know");
        // Unknown language still renders, escaped.
        let plain = render("```klingon\na < b\n```\n");
        assert!(plain.contains("a &lt; b"));
    }

    /// What a reader of the note sees inside each code block: tags gone, entities read.
    fn shown_code(html: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = html;
        while let Some(at) = rest.find("<pre ") {
            let from = at + rest[at..].find("<code>").unwrap() + "<code>".len();
            let to = from + rest[from..].find("</code></pre>").unwrap();
            let (mut text, mut in_tag) = (String::new(), false);
            for ch in rest[from..to].chars() {
                match ch {
                    '<' => in_tag = true,
                    '>' if in_tag => in_tag = false,
                    c if !in_tag => text.push(c),
                    _ => {}
                }
            }
            out.push(text.replace("&#10;", "\n").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&#x27;", "'").replace("&amp;", "&"));
            rest = &rest[to..];
        }
        out
    }

    #[test]
    fn code_reaches_anki_exactly_as_written() {
        let code = "\n    fn main() {\n\tlet a = 1 < 2 && 3 > 2; // \"q\" 'c' `tick`\n\n        println!(\"{a} &amp; é 日本\");\n    }";
        for lang in ["rust", "python", "c", "", "klingon", "rust ignore"] {
            let html = render(&format!("Before `a < b`.\n\n```{lang}\n{code}\n```\n\nAfter."));
            assert_eq!(shown_code(&html), [code.to_string()], "{lang}: {html}");
            assert!(html.contains("white-space:pre") && !html.contains("class=") && html.contains("After."), "{html}");
        }
        // A longer fence holds a shorter one as text.
        let html = render("````md\n```rust\nlet x = 1;\n```\n````\n");
        assert_eq!(shown_code(&html), ["```rust\nlet x = 1;\n```".to_string()]);
        // Two blocks stay two, in order, and what is between them stays prose.
        let html = render("```c\nint a;\n```\nbetween\n```c\nint b;\n```\n");
        assert_eq!(shown_code(&html), ["int a;", "int b;"]);
        assert!(html.contains("<p>between</p>"));
    }

    fn code_line() -> impl proptest::strategy::Strategy<Value = String> {
        use proptest::prelude::*;
        // Indent, then anything a line of code may hold: markup characters, quotes, backticks, tabs, other scripts.
        ("[ \t]{0,6}", prop::collection::vec(prop_oneof![
            "[a-zA-Z0-9_]{1,8}".prop_map(String::from),
            prop::sample::select(vec!["<", ">", "&", "&amp;", "&lt;", "\"", "'", "`", "``", "#", "##", "- ", "*", "_", "[x](y)", "<b>", "</pre>", "</code>", "<!--", "{", "}", "(", ")", ";", "::", "->", "=>", "//", "/*", "\\", "\t", "  ", "é", "日本", "🙂", "$", "%", "|", "~~~"]).prop_map(String::from),
        ], 0..8)).prop_map(|(indent, parts)| format!("{indent}{}", parts.join(" ")).trim_end().to_string())
    }

    proptest::proptest! {
        /// Whatever the code holds, in whatever language: the note shows it character for
        /// character (only blank space after the last line goes), and it cannot break out of its block.
        #[test]
        fn any_code_block_is_shown_exactly(
            lines in proptest::collection::vec(code_line(), 1..12),
            lang in proptest::sample::select(vec!["", "rust", "python", "c", "cpp", "js", "sh", "go", "sql", "asm", "html", "md", "nosuchlanguage"]),
            before in "([a-zA-Z][a-zA-Z ,.]{0,30})?",
            after in "([a-zA-Z][a-zA-Z ,.]{0,30})?",
        ) {
            let code = lines.join("\n");
            // A line that would end the fence is not code that can be written in it.
            proptest::prop_assume!(!lines.iter().any(|l| l.trim_start().starts_with("```")) && !code.trim().is_empty());
            let html = render(&format!("{before}\n\n```{lang}\n{code}\n```\n\n{after}\n"));
            let shown = shown_code(&html);
            proptest::prop_assert_eq!(shown.len(), 1, "{}", html);
            proptest::prop_assert_eq!(&shown[0], code.trim_end(), "{}", html);
            proptest::prop_assert_eq!(html.matches("<pre ").count(), 1);
            proptest::prop_assert_eq!(html.matches("</pre>").count(), 1);
            proptest::prop_assert!(!html.contains("class=") && !html.contains("<script"));
            // The same code inside a card comes out of the card file as it went in.
            let card = format!("## Front\nWhat does this do?\n## Back\nIt does this:\n\n```{lang}\n{code}\n```\n");
            let cards = parse(&card);
            proptest::prop_assert_eq!(cards.len(), 1, "{}", card);
            proptest::prop_assert_eq!(shown_code(&render(&cards[0].back)), vec![code.trim_end().to_string()]);
        }

        /// Inline code: shown as written, never read as markup.
        #[test]
        fn any_inline_code_is_shown_exactly(word in "[a-zA-Z0-9<>&\"'_#*\\[\\](){};:=+-]{1,20}") {
            let html = render(&format!("Why is `{word}` so?"));
            let from = html.find("<code style").map(|i| i + html[i..].find('>').unwrap() + 1).unwrap();
            let to = from + html[from..].find("</code>").unwrap();
            let shown = html[from..to].replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
            proptest::prop_assert_eq!(shown, word.trim());
        }
    }

    #[test]
    fn stamps_and_restamps_note_ids() {
        let cards = parse(TWO);
        let stamped = stamp_note_id(TWO, &cards[0], 42);
        let again = parse(&stamped);
        assert_eq!(again[0].note_id, Some(42));
        assert_eq!(again[1].note_id, Some(1_700_000_000_001));
        assert_eq!(again[0].back, cards[0].back);
        let restamped = stamp_note_id(&stamped, &again[0], 43);
        assert_eq!(parse(&restamped)[0].note_id, Some(43));
        assert_eq!(restamped.matches("anki:").count(), 2);
    }
}
