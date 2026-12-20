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
static NOTE_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^<!--\s*anki:\s*(\d+)\s*-->\s*$").unwrap());
static HTML_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?[a-zA-Z][a-zA-Z0-9]*(\s[^<>]*)?>").unwrap());
static YES_NO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(is|are|was|were|does|do|did|can|could|will|would|should|has|have|had|must)\b").unwrap()
});

#[derive(Clone, Debug, PartialEq, Default)]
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    /// Blocks sending.
    Error,
}

#[derive(Clone, Debug, PartialEq)]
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
                            severity: Severity::Warning,
                            code: "raw-html",
                            message: format!("raw HTML `{}` is passed to Anki as-is; put it in backticks if you mean it as text", m.as_str()),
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
        .map(|w| w.to_lowercase())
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
    let inner = match syntax {
        Some(syntax) => highlighted_html_for_string(code, &SYNTAXES, syntax, &THEME)
            .ok()
            .and_then(|html| {
                // Keep syntect's coloured spans, replace its <pre> with our own styling.
                let start = html.find('>')? + 1;
                let end = html.rfind("</pre>")?;
                Some(html[start..end].trim_matches('\n').trim_end().to_string())
            })
            .unwrap_or_else(|| escape(code.trim_end())),
        None => escape(code.trim_end()),
    };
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

/// Mark a card as sent by writing its note id under the card.
pub fn stamp_note_id(text: &str, card: &Card, note_id: i64) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let stamp = format!("<!-- anki: {note_id} -->");
    // Replace an existing stamp inside the card, else add one after its last content line.
    let (from, to) = (card.back_line, (card.end_line - 1).min(lines.len()));
    if let Some(i) = (from..to).find(|i| NOTE_ID.is_match(&lines[*i])) {
        lines[i] = stamp;
    } else {
        let mut at = to;
        while at > from && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        lines.insert(at, stamp);
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(cards[1].note_id, Some(1700000000001));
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

    #[test]
    fn stamps_and_restamps_note_ids() {
        let cards = parse(TWO);
        let stamped = stamp_note_id(TWO, &cards[0], 42);
        let again = parse(&stamped);
        assert_eq!(again[0].note_id, Some(42));
        assert_eq!(again[1].note_id, Some(1700000000001));
        assert_eq!(again[0].back, cards[0].back);
        let restamped = stamp_note_id(&stamped, &again[0], 43);
        assert_eq!(parse(&restamped)[0].note_id, Some(43));
        assert_eq!(restamped.matches("anki:").count(), 2);
    }
}
