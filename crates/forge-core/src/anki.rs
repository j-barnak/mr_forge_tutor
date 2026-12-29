//! `AnkiConnect` client.
//!
//! Only notes are ever added or updated. Nothing here answers cards, changes
//! due dates, suspends, or deletes: Anki's own schedule is never touched.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};

use crate::cards::{render, Card};

#[derive(Clone)]
pub struct Anki {
    url: String,
    http: reqwest::Client,
}

/// A note that looks like the card about to be sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Existing {
    pub note_id: i64,
    pub front: String,
}

/// Review trouble on a sent card, pulled from Anki for the tutor to act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flag {
    pub note_id: i64,
    pub source: Option<String>,
    pub lapses: i64,
    pub front: String,
}

fn strip_html(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a send did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    Added(i64),
    Updated(i64),
    /// An earlier send had made the note without it being recorded here; it was taken up again.
    Adopted(i64),
    /// The card changed kind (a cloze, or no longer one), which a note cannot: a new note was
    /// added and the old one left as it was.
    Remade { id: i64, old: i64 },
}

impl Sent {
    #[must_use]
    pub const fn id(self) -> i64 {
        match self {
            Self::Added(id) | Self::Updated(id) | Self::Adopted(id) | Self::Remade { id, .. } => id,
        }
    }
}

/// A tag that names the card by the words of its Front, so its note can be found again
/// whatever the Front holds.
#[must_use]
pub fn front_tag(card: &Card) -> String {
    let plain = strip_html(&render(&card.front)).to_lowercase();
    let mut h: u32 = 0x811c_9dc5;
    for b in plain.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    format!("forge::card::{h:08x}")
}

/// Whether Anki holds the field as sent. Anki may store accented letters in another
/// (equal) form, so those are left out of the comparison.
fn same_field(got: &str, sent: &str) -> bool {
    let ascii = |s: &str| s.chars().filter(char::is_ascii).collect::<String>();
    got == sent || ascii(got) == ascii(sent)
}

/// Anki's own note type for a sentence with gaps.
pub const CLOZE_TYPE: &str = "Cloze";

/// The topic a note was made from, read from its tags: `forge::<chapter>::<id>`.
/// The tag that names the card itself (`forge::card::<hash>`) is not one.
pub fn source_of(tags: &[&str]) -> Option<String> {
    tags.iter().find_map(|t| {
        let rest = t.strip_prefix("forge::")?;
        let (chapter, id) = rest.rsplit_once("::")?;
        (chapter != "card" && !chapter.is_empty() && !id.is_empty()).then(|| format!("{chapter}/{id}"))
    })
}

/// The deck a chapter's new cards go to when none is written: the root deck, then the
/// chapter's book and section, the way Anki nests decks. `Forge::Crypto::BlockCiphers`.
pub fn deck_for(root: &str, place: &str) -> String {
    let root = root.trim().trim_matches(':');
    let place = crate::tree::clean(place);
    match (root.is_empty(), place.is_empty()) {
        (_, true) => root.to_string(),
        (true, false) => place,
        (false, false) if crate::tree::under(&place, root) => place,
        (false, false) => format!("{root}::{place}"),
    }
}

/// Tags stored on the note: the card's own, plus the drill card it came from.
pub fn note_tags(card: &Card) -> Vec<String> {
    let mut tags: Vec<String> = card.tags.iter().map(|t| t.replace(' ', "_")).collect();
    tags.push("forge".to_string());
    if let Some(src) = &card.source {
        tags.push(format!("forge::{}", src.replace('/', "::")));
    }
    tags
}

impl Anki {
    pub fn new(url: &str) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(8))
            .build()
            .unwrap_or_default();
        Self { url: url.to_string(), http }
    }

    async fn call(&self, action: &str, params: Value) -> Result<Value> {
        let body = json!({ "action": action, "version": 6, "params": params });
        let resp: Value = self
            .http
            .post(&self.url)
            .json(&body)
            .send()
            .await
            .context("Anki is not reachable. Open Anki with the AnkiConnect add-on (2055492159) installed")?
            .json()
            .await
            .context("AnkiConnect sent an unreadable reply")?;
        if let Some(err) = resp.get("error").filter(|e| !e.is_null()) {
            bail!("Anki: {}", err.as_str().unwrap_or("unknown error"));
        }
        Ok(resp.get("result").cloned().unwrap_or(Value::Null))
    }

    /// True if Anki is running with `AnkiConnect`.
    pub async fn available(&self) -> bool {
        self.call("version", json!({})).await.is_ok()
    }

    pub async fn decks(&self) -> Result<Vec<String>> {
        let v = self.call("deckNames", json!({})).await?;
        let mut decks: Vec<String> = serde_json::from_value(v)?;
        decks.sort();
        Ok(decks)
    }

    /// Notes whose Front has the same words as this card's and that are not this card's own:
    /// someone else's, or another card's here (`claimed`). A note this app made that no card
    /// owns is not one of them; `send` takes it up again.
    pub async fn duplicates(&self, card: &Card, note_type: &str, claimed: &[i64]) -> Result<Vec<Existing>> {
        let plain = strip_html(&render(&card.front));
        let ids = self.same_front(card, note_type).await?;
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let infos = self.call("notesInfo", json!({ "notes": ids })).await?;
        let mut out = Vec::new();
        for info in infos.as_array().into_iter().flatten() {
            let id = info["noteId"].as_i64().unwrap_or(0);
            let front = strip_html(info["fields"]["Front"]["value"].as_str().unwrap_or(""));
            let ours = info["tags"].as_array().is_some_and(|t| t.iter().any(|t| t.as_str() == Some("forge")));
            if Some(id) != card.note_id && front == plain && (!ours || claimed.contains(&id)) {
                out.push(Existing { note_id: id, front });
            }
        }
        Ok(out)
    }

    /// Put the card in Anki so that it is there exactly once, as written.
    ///
    /// The note it was sent as is updated. A card with no note of its own first looks for the
    /// note an earlier send made and could not record (the app stopped between the two): that
    /// one is taken up again instead of a second being added. `claimed` are the notes other
    /// cards here already own; `adopt` off always adds (a deliberate second note).
    /// Whatever was written is read back and compared before this returns.
    pub async fn send(&self, card: &Card, default_deck: &str, note_type: &str, adopt: bool, claimed: &[i64]) -> Result<Sent> {
        let deck = if card.deck.trim().is_empty() { default_deck } else { card.deck.trim() };
        // A cloze may have nothing more to say: then nothing is sent for it, not an empty box.
        let (front, back) = (render(&card.front), if card.back.trim().is_empty() { String::new() } else { render(&card.back) });
        // A sentence with gaps goes to Anki as its own Cloze note; everything else as the note type chosen.
        let (note_type, first, second) = if card.is_cloze() { (CLOZE_TYPE, "Text", "Back Extra") } else { (note_type, "Front", "Back") };
        let fields = json!({ first: front, second: back });
        let mut tags = note_tags(card);
        tags.push(front_tag(card));
        // A note keeps its kind for life: one that is not of this card's kind is left alone.
        let outgrown = match card.note_id {
            Some(id) => self.holds_field(id, first).await? == Some(false),
            None => false,
        };
        let mine = match card.note_id {
            // Unless a note of the right kind was left from before the card last changed kind.
            Some(_) if outgrown && adopt => self.unrecorded(card, note_type, claimed).await?.map(|id| (id, true)),
            Some(_) if outgrown => None,
            Some(id) if self.exists(id).await? => Some((id, false)),
            _ if adopt => self.unrecorded(card, note_type, claimed).await?.map(|id| (id, true)),
            _ => None,
        };
        let (id, sent) = if let Some((id, adopted)) = mine {
            self.call("updateNoteFields", json!({ "note": { "id": id, "fields": fields } })).await?;
            self.call("addTags", json!({ "notes": [id], "tags": tags.join(" ") })).await?;
            (id, if adopted { Sent::Adopted(id) } else { Sent::Updated(id) })
        } else {
            self.call("createDeck", json!({ "deck": deck })).await?;
            let note = json!({ "deckName": deck, "modelName": note_type, "fields": fields, "tags": tags, "options": { "allowDuplicate": true } });
            let id = self.call("addNote", json!({ "note": note })).await?.as_i64().ok_or_else(|| anyhow!("Anki did not return a note id"))?;
            (id, card.note_id.filter(|_| outgrown).map_or(Sent::Added(id), |old| Sent::Remade { id, old }))
        };
        let (got_front, got_back, _) = self.read_back(id).await.context("the card was sent, but Anki could not show it back")?;
        if !same_field(&got_front, &front) || !same_field(&got_back, &back) {
            bail!("Anki holds something other than what was sent for note {id}; look at it in Anki, then send again");
        }
        Ok(sent)
    }

    /// Whether a note has a field of this name. `None` when there is no such note.
    async fn holds_field(&self, id: i64, name: &str) -> Result<Option<bool>> {
        let info = self.call("notesInfo", json!({ "notes": [id] })).await?;
        Ok(info.as_array().and_then(|a| a.first()).filter(|n| n.get("noteId").is_some()).and_then(|n| n["fields"].as_object()).map(|f| f.contains_key(name)))
    }

    async fn exists(&self, id: i64) -> Result<bool> {
        let info = self.call("notesInfo", json!({ "notes": [id] })).await?;
        Ok(info.as_array().is_some_and(|a| a.first().is_some_and(|n| n.get("noteId").is_some())))
    }

    /// A note this app made for this card that no card here owns: same Front, tagged as ours.
    async fn unrecorded(&self, card: &Card, note_type: &str, claimed: &[i64]) -> Result<Option<i64>> {
        let by_tag: Vec<i64> = serde_json::from_value(self.call("findNotes", json!({ "query": format!("\"tag:{}\"", front_tag(card)) })).await?).unwrap_or_default();
        let by_front = self.same_front(card, note_type).await?;
        let plain = strip_html(&render(&card.front));
        let mut ids: Vec<i64> = by_tag.into_iter().chain(by_front).filter(|id| !claimed.contains(id) && Some(*id) != card.note_id).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return Ok(None);
        }
        let infos = self.call("notesInfo", json!({ "notes": ids })).await?;
        Ok(infos.as_array().into_iter().flatten().find_map(|n| {
            let ours = n["tags"].as_array().is_some_and(|t| t.iter().any(|t| t.as_str() == Some("forge")));
            let held = n["fields"]["Front"]["value"].as_str().or_else(|| n["fields"]["Text"]["value"].as_str()).unwrap_or("");
            let same = strip_html(held) == plain;
            if ours && same { n["noteId"].as_i64() } else { None }
        }))
    }

    async fn same_front(&self, card: &Card, note_type: &str) -> Result<Vec<i64>> {
        // A cloze is found again by the tag that names it: its gaps do not search well.
        if card.is_cloze() {
            return Ok(vec![]);
        }
        let plain = strip_html(&render(&card.front));
        let probe: String = plain.chars().filter(|c| *c != '"' && *c != '\\').take(120).collect();
        if probe.trim().is_empty() {
            return Ok(vec![]);
        }
        let query = format!("note:\"{note_type}\" \"Front:*{}*\"", probe.trim().replace('*', "").replace('_', " "));
        Ok(serde_json::from_value(self.call("findNotes", json!({ "query": query })).await?)?)
    }

    /// The Front and Back Anki holds for a note, and its deck, read back for checking.
    pub async fn read_back(&self, note_id: i64) -> Result<(String, String, String)> {
        let info = self.call("notesInfo", json!({ "notes": [note_id] })).await?;
        let note = info.as_array().and_then(|a| a.first()).filter(|n| n.get("noteId").is_some()).ok_or_else(|| anyhow!("Anki has no note {note_id}"))?;
        let field = |name: &str| {
            let other = if name == "Front" { "Text" } else { "Back Extra" };
            note["fields"][name]["value"].as_str().or_else(|| note["fields"][other]["value"].as_str()).unwrap_or("").to_string()
        };
        let card = note["cards"].as_array().and_then(|c| c.first()).cloned().unwrap_or(Value::Null);
        let cards = self.call("cardsInfo", json!({ "cards": [card] })).await?;
        let deck = cards.as_array().and_then(|a| a.first()).and_then(|c| c["deckName"].as_str()).unwrap_or("").to_string();
        Ok((field("Front"), field("Back"), deck))
    }

    /// Sent cards that keep being forgotten in Anki (2 or more lapses).
    pub async fn flags(&self) -> Result<Vec<Flag>> {
        let ids: Vec<i64> =
            serde_json::from_value(self.call("findCards", json!({ "query": "tag:forge prop:lapses>=2" })).await?)?;
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let infos = self.call("cardsInfo", json!({ "cards": ids })).await?;
        let mut flags = Vec::new();
        for info in infos.as_array().into_iter().flatten() {
            let note_id = info["note"].as_i64().unwrap_or(0);
            let tags = self.call("getNoteTags", json!({ "note": note_id })).await.unwrap_or(Value::Null);
            let tags: Vec<&str> = tags.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let source = source_of(&tags);
            flags.push(Flag {
                note_id,
                source,
                lapses: info["lapses"].as_i64().unwrap_or(0),
                front: strip_html(info["fields"]["Front"]["value"].as_str().or_else(|| info["fields"]["Text"]["value"].as_str()).unwrap_or("")),
            });
        }
        Ok(flags)
    }

    /// Ask Anki to sync with `AnkiWeb`.
    pub async fn sync(&self) -> Result<()> {
        self.call("sync", json!({})).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_topic_of_a_note_is_read_from_its_tags_whatever_their_order() {
        assert_eq!(source_of(&["forge", "forge::card::0a1b2c3d", "crypto", "forge::sc-ch4::D7"]), Some("sc-ch4/D7".into()));
        assert_eq!(source_of(&["forge::sc-ch4::D7", "forge::card::0a1b2c3d"]), Some("sc-ch4/D7".into()));
        assert_eq!(source_of(&["forge", "forge::card::0a1b2c3d"]), None, "a card made by hand has no topic");
        assert_eq!(source_of(&[]), None);
    }

    #[test]
    fn a_new_card_goes_to_the_deck_of_its_chapters_book() {
        assert_eq!(deck_for("Forge", "Crypto::BlockCiphers"), "Forge::Crypto::BlockCiphers");
        assert_eq!(deck_for("Forge", ""), "Forge");
        assert_eq!(deck_for("", "Crypto"), "Crypto");
        assert_eq!(deck_for("BookDojo", "bookdojo::Crypto"), "bookdojo::Crypto", "already under the root: not nested twice");
        assert_eq!(deck_for(" Forge ", " OS :: OSTEP "), "Forge::OS::OSTEP");
    }

    #[test]
    fn tags_carry_the_source_card() {
        let card = Card { tags: vec!["crypto".into(), "block ciphers".into()], source: Some("sc-ch4/D7".into()), ..Default::default() };
        assert_eq!(note_tags(&card), vec!["crypto", "block_ciphers", "forge", "forge::sc-ch4::D7"]);
        assert!(front_tag(&card).starts_with("forge::card::"));
    }

    #[test]
    fn strips_markup_for_comparison() {
        assert_eq!(strip_html("<div style=\"x\"><p>Why is <code>a &lt; b</code>\n true?</p></div>"), "Why is a < b true?");
    }

    /// A stand-in `AnkiConnect` on a port of its own. It can be told to do an add and then
    /// drop the answer, the way a stopped app or a cut connection loses it.
    #[derive(Default)]
    struct World {
        notes: std::collections::BTreeMap<i64, Value>,
        next: i64,
        actions: Vec<String>,
        /// Do the next add, then answer with an error.
        lose_next_add: bool,
        /// Answer the next call of any kind with an error, having done nothing.
        refuse_next: bool,
    }

    fn fake() -> (Anki, std::sync::Arc<std::sync::Mutex<World>>) {
        use std::io::{Read, Write};
        let world = std::sync::Arc::new(std::sync::Mutex::new(World { next: 1000, ..World::default() }));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let w = world.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                let body = loop {
                    let Ok(n) = stream.read(&mut buf) else { break None };
                    if n == 0 {
                        break None;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    let Some(at) = raw.windows(4).position(|x| x == b"\r\n\r\n") else { continue };
                    let head = String::from_utf8_lossy(&raw[..at]).to_lowercase();
                    let len: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                    if raw.len() >= at + 4 + len {
                        break Some(raw[at + 4..at + 4 + len].to_vec());
                    }
                };
                let Some(body) = body else { continue };
                let req: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let reply = answer(&mut w.lock().unwrap(), &req).to_string();
                let _ = write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len());
            }
        });
        (Anki::new(&url), world)
    }

    fn answer(w: &mut World, req: &Value) -> Value {
        let (action, p) = (req["action"].as_str().unwrap_or(""), &req["params"]);
        w.actions.push(action.to_string());
        if std::mem::take(&mut w.refuse_next) {
            return json!({ "result": null, "error": "collection is busy" });
        }
        let ids = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_i64).collect::<Vec<_>>();
        let result = match action {
            "version" => json!(6),
            "createDeck" => json!(1),
            "addNote" => {
                w.next += 1;
                let id = w.next;
                w.notes.insert(id, p["note"].clone());
                if std::mem::take(&mut w.lose_next_add) {
                    return json!({ "result": null, "error": "connection lost" });
                }
                json!(id)
            }
            "updateNoteFields" => {
                let id = p["note"]["id"].as_i64().unwrap_or(0);
                match w.notes.get_mut(&id) {
                    // Anki refuses a field the note's kind does not have.
                    Some(n) if p["note"]["fields"].as_object().is_some_and(|f| f.keys().any(|k| n["fields"].get(k).is_none())) => {
                        return json!({ "result": null, "error": "no such field" });
                    }
                    Some(n) => n["fields"] = p["note"]["fields"].clone(),
                    None => return json!({ "result": null, "error": "note was not found" }),
                }
                Value::Null
            }
            "addTags" => {
                for id in ids(&p["notes"]) {
                    if let Some(n) = w.notes.get_mut(&id) {
                        let mut tags: Vec<String> = n["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect();
                        tags.extend(p["tags"].as_str().unwrap_or("").split_whitespace().map(String::from));
                        tags.sort();
                        tags.dedup();
                        n["tags"] = json!(tags);
                    }
                }
                Value::Null
            }
            "notesInfo" => json!(ids(&p["notes"])
                .iter()
                .map(|id| {
                    w.notes.get(id).map_or_else(
                        || json!({}),
                        |n| {
                            // Every field the note's kind has, as Anki lists them.
                            let fields: serde_json::Map<String, Value> = n["fields"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), json!({ "value": v }))).collect();
                            json!({ "noteId": id, "modelName": n["modelName"], "tags": n["tags"], "cards": [id], "fields": fields })
                        },
                    )
                })
                .collect::<Vec<_>>()),
            "cardsInfo" => json!(ids(&p["cards"]).iter().map(|id| json!({ "cardId": id, "deckName": w.notes.get(id).map_or(Value::Null, |n| n["deckName"].clone()) })).collect::<Vec<_>>()),
            "findNotes" => {
                let q = p["query"].as_str().unwrap_or("");
                let found: Vec<i64> = if let Some(tag) = q.strip_prefix("\"tag:").and_then(|r| r.strip_suffix('"')) {
                    w.notes.iter().filter(|(_, n)| n["tags"].as_array().is_some_and(|t| t.iter().any(|t| t.as_str() == Some(tag)))).map(|(id, _)| *id).collect()
                } else if let Some(probe) = q.split("\"Front:*").nth(1).and_then(|r| r.strip_suffix("*\"")) {
                    // Anki matches the stored field, markup and all, without regard to case.
                    w.notes.iter().filter(|(_, n)| n["fields"]["Front"].as_str().unwrap_or("").to_lowercase().contains(&probe.to_lowercase())).map(|(id, _)| *id).collect()
                } else {
                    vec![]
                };
                json!(found)
            }
            other => return json!({ "result": null, "error": format!("unsupported action {other}") }),
        };
        json!({ "result": result, "error": null })
    }

    fn card(front: &str, back: &str) -> Card {
        Card { front: front.into(), back: back.into(), ..Default::default() }
    }

    #[tokio::test]
    async fn a_card_is_in_anki_once_and_as_written() {
        let (anki, world) = fake();
        let mut c = card("Why is `a < b` moved?", "Because:\n\n```rust\n    let s = String::new();\n\n    drop(s); // \"gone\"\n```\n");
        let sent = anki.send(&c, "Forge", "Basic", true, &[]).await.unwrap();
        assert!(matches!(sent, Sent::Added(_)));
        c.note_id = Some(sent.id());
        let (front, back, deck) = anki.read_back(sent.id()).await.unwrap();
        assert_eq!((front, back, deck.as_str()), (render(&c.front), render(&c.back), "Forge"));
        // Sent again after an edit: the same note, changed; not a second one.
        c.back.push_str("\nAnd more.\n");
        assert_eq!(anki.send(&c, "Forge", "Basic", true, &[]).await.unwrap(), Sent::Updated(sent.id()));
        assert_eq!(world.lock().unwrap().notes.len(), 1);
        assert_eq!(anki.read_back(sent.id()).await.unwrap().1, render(&c.back));
    }

    #[tokio::test]
    async fn a_send_cut_short_is_taken_up_again_not_doubled() {
        let (anki, world) = fake();
        // The note was made, and the answer never arrived: nothing was recorded here.
        let c = card("What does `<pre>` keep?", "White space.");
        world.lock().unwrap().lose_next_add = true;
        assert!(anki.send(&c, "Forge", "Basic", true, &[]).await.is_err());
        assert_eq!(world.lock().unwrap().notes.len(), 1);
        // The Back was even edited before the next try.
        let edited = card("What does `<pre>` keep?", "White space, as written.");
        assert!(anki.duplicates(&edited, "Basic", &[]).await.unwrap().is_empty(), "its own note is not someone else's");
        let sent = anki.send(&edited, "Forge", "Basic", true, &[]).await.unwrap();
        assert!(matches!(sent, Sent::Adopted(_)));
        let w = world.lock().unwrap();
        assert_eq!(w.notes.len(), 1);
        assert_eq!(w.notes[&sent.id()]["fields"]["Back"], render(&edited.back));
    }

    #[tokio::test]
    async fn someone_elses_note_is_never_taken_or_changed() {
        let (anki, world) = fake();
        // A note the learner made in Anki by hand, with the same Front.
        world.lock().unwrap().notes.insert(7, json!({ "deckName": "Mine", "fields": { "Front": render("What is a page?"), "Back": "my own words" }, "tags": ["os"] }));
        let c = card("What is a page?", "A fixed-size unit of memory.");
        assert_eq!(anki.duplicates(&c, "Basic", &[]).await.unwrap().len(), 1);
        let sent = anki.send(&c, "Forge", "Basic", true, &[]).await.unwrap();
        assert!(matches!(sent, Sent::Added(_)));
        assert_eq!(world.lock().unwrap().notes[&7]["fields"]["Back"], "my own words");
        // A note another card here owns is not taken either.
        let twin = card("What is a page?", "Second card, same Front.");
        assert!(matches!(anki.send(&twin, "Forge", "Basic", true, &[sent.id()]).await.unwrap(), Sent::Added(_)));
        // A note deleted in Anki is added again, never left missing.
        let mut c = c;
        c.note_id = Some(sent.id());
        world.lock().unwrap().notes.remove(&sent.id());
        let again = anki.send(&c, "Forge", "Basic", false, &[]).await.unwrap();
        assert!(matches!(again, Sent::Added(id) if id != sent.id()));
    }

    #[tokio::test]
    async fn a_sentence_with_gaps_goes_to_anki_as_a_cloze_note() {
        let (anki, world) = fake();
        let mut c = card("The return value is in {{c1::rax}}, the first argument in {{c2::rdi}}.", "");
        assert!(c.is_cloze());
        let sent = anki.send(&c, "Forge::x86", "Basic", true, &[]).await.unwrap();
        assert!(matches!(sent, Sent::Added(_)));
        {
            let w = world.lock().unwrap();
            let n = &w.notes[&sent.id()];
            assert_eq!(n["modelName"], "Cloze", "not the note type chosen for ordinary cards");
            assert_eq!(n["deckName"], "Forge::x86");
            assert!(n["fields"]["Text"].as_str().unwrap().contains("{{c1::rax}}") && n["fields"]["Text"].as_str().unwrap().contains("{{c2::rdi}}"));
            assert_eq!(n["fields"]["Back Extra"], "");
            assert!(n["fields"].get("Front").is_none());
            drop(w);
        }
        // Sent again after an edit: the same note, brought up to date.
        c.note_id = Some(sent.id());
        c.front = "The return value is in {{c1::rax}}, the first argument in {{c2::rdi::a register}}.".into();
        c.back = "System V convention.".into();
        assert_eq!(anki.send(&c, "Forge::x86", "Basic", true, &[]).await.unwrap(), Sent::Updated(sent.id()));
        {
            let w = world.lock().unwrap();
            assert_eq!(w.notes.len(), 1);
            assert!(w.notes[&sent.id()]["fields"]["Text"].as_str().unwrap().contains("{{c2::rdi::a register}}"));
            assert_eq!(w.notes[&sent.id()]["fields"]["Back Extra"], render("System V convention."));
        }
        // A send cut short is taken up again by the tag that names the card, not added twice.
        let fresh = card("A page table maps {{c1::virtual pages}} to physical frames.", "");
        world.lock().unwrap().lose_next_add = true;
        assert!(anki.send(&fresh, "Forge", "Basic", true, &[sent.id()]).await.is_err());
        world.lock().unwrap().lose_next_add = false;
        assert!(matches!(anki.send(&fresh, "Forge", "Basic", true, &[sent.id()]).await.unwrap(), Sent::Adopted(_)));
        assert_eq!(world.lock().unwrap().notes.len(), 2);
    }

    #[tokio::test]
    async fn a_card_that_changes_kind_gets_a_new_note_and_the_old_one_is_left_alone() {
        let (anki, world) = fake();
        let mut c = card("Where is the return value held?", "In `rax`.");
        let first = anki.send(&c, "Forge", "Basic", true, &[]).await.unwrap().id();
        c.note_id = Some(first);
        // Now written as a sentence with a gap.
        c.front = "The return value is held in {{c1::rax}}.".into();
        c.back = String::new();
        let sent = anki.send(&c, "Forge", "Basic", true, &[]).await.unwrap();
        let Sent::Remade { id, old } = sent else { panic!("{sent:?}") };
        assert_eq!(old, first);
        assert_ne!(id, first);
        {
            let w = world.lock().unwrap();
            assert_eq!(w.notes[&first]["fields"]["Front"], render("Where is the return value held?"), "the old note is as it was");
            assert_eq!(w.notes[&first]["fields"]["Back"], render("In `rax`."));
            assert_eq!(w.notes[&id]["modelName"], "Cloze");
        }
        // And back again, worded as before: the note left from then is taken up, not a third made.
        c.note_id = Some(id);
        c.front = "Where is the return value held?".into();
        c.back = "In `rax`, always.".into();
        let back = anki.send(&c, "Forge", "Basic", true, &[]).await.unwrap();
        assert_eq!(back, Sent::Adopted(first));
        let w = world.lock().unwrap();
        assert_eq!(w.notes.len(), 2);
        assert_eq!(w.notes[&first]["fields"]["Back"], render("In `rax`, always."));
        assert!(w.actions.iter().all(|a| a != "deleteNotes"));
        drop(w);
    }

    /// By hand only, against the Anki that is really open (`FORGE_REAL_ANKI=1`, `--ignored`):
    /// one ordinary card and one cloze go into a deck made for the test, are read back, and are
    /// brought up to date. Nothing else is touched, nothing is deleted, no sync is asked for.
    #[tokio::test]
    #[ignore = "adds two notes to the Anki that is open"]
    async fn the_real_anki_takes_a_card_and_a_cloze() {
        if std::env::var("FORGE_REAL_ANKI").is_err() {
            return;
        }
        let anki = Anki::new("http://127.0.0.1:8765");
        assert!(anki.available().await, "Anki with AnkiConnect is not reachable");
        let deck = "Forge Test (safe to delete)";
        let stamp = chrono::Utc::now().timestamp();
        let mut plain = card(&format!("Forge test {stamp}: where is the return value held, as in `x < 1`?"), "In `rax`.\n\n```c\nint f(void) { return 1; }\n```");
        plain.tags = vec!["forge-test".into()];
        let sent = anki.send(&plain, deck, "Basic", true, &[]).await.unwrap();
        assert!(matches!(sent, Sent::Added(_)), "{sent:?}");
        let (front, back, in_deck) = anki.read_back(sent.id()).await.unwrap();
        assert!(same_field(&front, &render(&plain.front)) && same_field(&back, &render(&plain.back)));
        assert_eq!(in_deck, deck);
        plain.note_id = Some(sent.id());
        plain.back = "In `rax`, by the System V convention.".into();
        assert_eq!(anki.send(&plain, deck, "Basic", true, &[]).await.unwrap(), Sent::Updated(sent.id()));
        assert!(same_field(&anki.read_back(sent.id()).await.unwrap().1, &render(&plain.back)));
        // Asked for again without its note id, as after a send cut short: taken up, not added twice.
        plain.note_id = None;
        assert_eq!(anki.send(&plain, deck, "Basic", true, &[]).await.unwrap(), Sent::Adopted(sent.id()));

        let mut cloze = card(&format!("Forge test {stamp}: the return value is held in {{{{c1::rax}}}}, the first argument in `{{{{c2::rdi::a register}}}}`."), "");
        cloze.tags = vec!["forge-test".into()];
        let made = anki.send(&cloze, deck, "Basic", true, &[sent.id()]).await.unwrap();
        assert!(matches!(made, Sent::Added(_)), "{made:?}");
        let (text, extra, in_deck) = anki.read_back(made.id()).await.unwrap();
        assert!(text.contains("{{c1::rax}}") && text.contains("{{c2::rdi::a register}}"), "{text}");
        assert_eq!((extra.as_str(), in_deck.as_str()), ("", deck));
        // Anki made one card for each gap.
        let info = anki.call("notesInfo", json!({ "notes": [made.id()] })).await.unwrap();
        assert_eq!(info[0]["modelName"], "Cloze");
        assert_eq!(info[0]["cards"].as_array().map(Vec::len), Some(2), "{info}");
        cloze.note_id = Some(made.id());
        cloze.back = "System V.".into();
        assert_eq!(anki.send(&cloze, deck, "Basic", true, &[sent.id()]).await.unwrap(), Sent::Updated(made.id()));
        // The card changes kind: a new note, the cloze left as it was.
        cloze.front = format!("Forge test {stamp}: which register holds the return value?");
        cloze.back = "`rax`".into();
        let remade = anki.send(&cloze, deck, "Basic", true, &[sent.id()]).await.unwrap();
        assert!(matches!(remade, Sent::Remade { old, .. } if old == made.id()), "{remade:?}");
        assert!(anki.read_back(made.id()).await.unwrap().0.contains("{{c1::rax}}"));
        // Reading what keeps lapsing works on a real collection too.
        anki.flags().await.unwrap();
    }

    #[derive(Clone, Debug)]
    enum Op {
        /// The card is rewritten as a sentence with a gap, or back as a question.
        Kind(usize),
        Send(usize),
        Edit(usize, String),
        /// The app stops right after Anki made the note.
        CutShort(usize),
        /// Anki answers one call with an error, having done nothing.
        Refuse(usize),
        DeletedInAnki(usize),
    }

    fn ops() -> impl proptest::strategy::Strategy<Value = Vec<Op>> {
        use proptest::prelude::*;
        let code = prop::sample::select(vec!["x", "a < b && c > d", "    indented();", "\tlet s = \"q\";", "</pre><b>", "`tick`", "é 日本", "# not a heading", "", "```"]);
        prop::collection::vec(
            prop_oneof![
                4 => (0usize..4).prop_map(Op::Send),
                3 => ((0usize..4), prop::collection::vec(code, 1..5)).prop_map(|(i, lines)| Op::Edit(i, lines.join("\n"))),
                2 => (0usize..4).prop_map(Op::CutShort),
                1 => (0usize..4).prop_map(Op::Refuse),
                1 => (0usize..4).prop_map(Op::DeletedInAnki),
                2 => (0usize..4).prop_map(Op::Kind),
            ],
            1..40,
        )
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]
        /// Any run of sends, edits, lost answers, refusals and notes deleted in Anki: once every
        /// card has been sent again, each card is in Anki exactly once, exactly as written, and
        /// nothing was ever deleted or rescheduled there.
        #[test]
        fn cards_and_anki_always_come_to_agree(ops in ops()) {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let (anki, world) = fake();
            let mut cards: Vec<Card> = (0..4).map(|i| card(&format!("Question {i} about `x < {i}`?"), "First answer.")).collect();
            let claimed = |cards: &[Card], i: usize| cards.iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, c)| c.note_id).collect::<Vec<_>>();
            for op in ops {
                match op {
                    Op::Send(i) => {
                        let sent = rt.block_on(anki.send(&cards[i], "Forge", "Basic", true, &claimed(&cards, i))).unwrap();
                        cards[i].note_id = Some(sent.id());
                    }
                    Op::Edit(i, code) => cards[i].back = format!("Like so:\n\n````text\n{code}\n````\n"),
                    Op::Kind(i) => {
                        cards[i].front = if cards[i].is_cloze() { format!("Question {i} about `x < {i}`?") } else { format!("Question {i} is about `{{{{c1::x < {i}}}}}`.") };
                    }
                    Op::CutShort(i) => {
                        // A note is added when the card has none, or has one of the other kind.
                        let first = if cards[i].is_cloze() { "Text" } else { "Front" };
                        let fresh = cards[i].note_id.is_none_or(|id| world.lock().unwrap().notes.get(&id).is_none_or(|n| n["fields"].get(first).is_none()));
                        world.lock().unwrap().lose_next_add = true;
                        let out = rt.block_on(anki.send(&cards[i], "Forge", "Basic", true, &claimed(&cards, i)));
                        world.lock().unwrap().lose_next_add = false;
                        // Only an add can be lost this way; an update or a taking-up goes through.
                        match out {
                            Ok(sent) => cards[i].note_id = Some(sent.id()),
                            Err(_) => proptest::prop_assert!(fresh),
                        }
                    }
                    Op::Refuse(i) => {
                        world.lock().unwrap().refuse_next = true;
                        proptest::prop_assert!(rt.block_on(anki.send(&cards[i], "Forge", "Basic", true, &claimed(&cards, i))).is_err());
                        world.lock().unwrap().refuse_next = false;
                    }
                    Op::DeletedInAnki(i) => {
                        if let Some(id) = cards[i].note_id {
                            world.lock().unwrap().notes.remove(&id);
                        }
                    }
                }
                // At no point does a card have two notes.
                let w = world.lock().unwrap();
                for c in &cards {
                    let tag = front_tag(c);
                    let n = w.notes.values().filter(|n| n["tags"].as_array().is_some_and(|t| t.iter().any(|t| t.as_str() == Some(tag.as_str())))).count();
                    proptest::prop_assert!(n <= 1, "{n} notes for {}", c.front);
                }
                drop(w);
            }
            for i in 0..cards.len() {
                let sent = rt.block_on(anki.send(&cards[i], "Forge", "Basic", true, &claimed(&cards, i))).unwrap();
                cards[i].note_id = Some(sent.id());
            }
            let w = world.lock().unwrap();
            // One note for each card as it now stands; at most one more left from when it was of the other kind.
            proptest::prop_assert!(w.notes.len() >= cards.len() && w.notes.len() <= cards.len() * 2, "{} notes", w.notes.len());
            for c in &cards {
                let n = &w.notes[&c.note_id.unwrap()];
                let (first, second, kind) = if c.is_cloze() { ("Text", "Back Extra", "Cloze") } else { ("Front", "Back", "Basic") };
                proptest::prop_assert_eq!(n["modelName"].as_str().unwrap(), kind);
                proptest::prop_assert_eq!(n["fields"][first].as_str().unwrap(), render(&c.front));
                proptest::prop_assert_eq!(n["fields"][second].as_str().unwrap(), if c.back.trim().is_empty() { String::new() } else { render(&c.back) });
                let tag = front_tag(c);
                let n = w.notes.values().filter(|n| n["tags"].as_array().is_some_and(|t| t.iter().any(|t| t.as_str() == Some(tag.as_str())))).count();
                proptest::prop_assert_eq!(n, 1);
            }
            let allowed = ["version", "createDeck", "addNote", "updateNoteFields", "addTags", "notesInfo", "cardsInfo", "findNotes"];
            proptest::prop_assert!(w.actions.iter().all(|a| allowed.contains(&a.as_str())), "{:?}", w.actions);
            drop(w);
        }
    }

    #[tokio::test]
    async fn unreachable_anki_is_reported_plainly() {
        let anki = Anki::new("http://127.0.0.1:9");
        assert!(!anki.available().await);
        let err = anki.decks().await.unwrap_err().to_string();
        assert!(err.contains("Anki is not reachable"), "{err}");
    }
}
