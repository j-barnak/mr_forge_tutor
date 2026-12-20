//! AnkiConnect client.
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
#[derive(Clone, Debug, PartialEq)]
pub struct Existing {
    pub note_id: i64,
    pub front: String,
}

/// Review trouble on a sent card, pulled from Anki for the tutor to act on.
#[derive(Clone, Debug, PartialEq)]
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
    pub fn new(url: &str) -> Anki {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(8))
            .build()
            .unwrap_or_default();
        Anki { url: url.to_string(), http }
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

    /// True if Anki is running with AnkiConnect.
    pub async fn available(&self) -> bool {
        self.call("version", json!({})).await.is_ok()
    }

    pub async fn decks(&self) -> Result<Vec<String>> {
        let v = self.call("deckNames", json!({})).await?;
        let mut decks: Vec<String> = serde_json::from_value(v)?;
        decks.sort();
        Ok(decks)
    }

    /// Notes whose Front has the same words as this card's.
    pub async fn duplicates(&self, card: &Card, note_type: &str) -> Result<Vec<Existing>> {
        let plain = strip_html(&render(&card.front));
        let probe: String = plain.chars().filter(|c| *c != '"' && *c != '\\').take(120).collect();
        if probe.trim().is_empty() {
            return Ok(vec![]);
        }
        let query = format!("note:\"{note_type}\" \"Front:*{}*\"", probe.trim().replace('*', "").replace('_', " "));
        let ids: Vec<i64> = serde_json::from_value(self.call("findNotes", json!({ "query": query })).await?)?;
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let infos = self.call("notesInfo", json!({ "notes": ids })).await?;
        let mut out = Vec::new();
        for info in infos.as_array().into_iter().flatten() {
            let id = info["noteId"].as_i64().unwrap_or(0);
            let front = strip_html(info["fields"]["Front"]["value"].as_str().unwrap_or(""));
            if Some(id) != card.note_id && front == plain {
                out.push(Existing { note_id: id, front });
            }
        }
        Ok(out)
    }

    /// Add the card as a new note, or update the fields of the note it was sent as.
    /// Returns the note id.
    pub async fn send(&self, card: &Card, default_deck: &str, note_type: &str) -> Result<i64> {
        let deck = if card.deck.trim().is_empty() { default_deck } else { card.deck.trim() };
        let fields = json!({ "Front": render(&card.front), "Back": render(&card.back) });
        if let Some(id) = card.note_id {
            let exists = self.call("notesInfo", json!({ "notes": [id] })).await?;
            if exists.as_array().is_some_and(|a| a.first().is_some_and(|n| n.get("noteId").is_some())) {
                self.call("updateNoteFields", json!({ "note": { "id": id, "fields": fields } })).await?;
                self.call("addTags", json!({ "notes": [id], "tags": note_tags(card).join(" ") })).await?;
                return Ok(id);
            }
        }
        self.call("createDeck", json!({ "deck": deck })).await?;
        let note = json!({
            "deckName": deck,
            "modelName": note_type,
            "fields": fields,
            "tags": note_tags(card),
            "options": { "allowDuplicate": true },
        });
        let id = self.call("addNote", json!({ "note": note })).await?;
        id.as_i64().ok_or_else(|| anyhow!("Anki did not return a note id"))
    }

    /// The Front and Back Anki holds for a note, and its deck, read back for checking.
    pub async fn read_back(&self, note_id: i64) -> Result<(String, String, String)> {
        let info = self.call("notesInfo", json!({ "notes": [note_id] })).await?;
        let note = info.as_array().and_then(|a| a.first()).filter(|n| n.get("noteId").is_some()).ok_or_else(|| anyhow!("Anki has no note {note_id}"))?;
        let field = |name: &str| note["fields"][name]["value"].as_str().unwrap_or("").to_string();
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
            let source = tags.as_array().into_iter().flatten().filter_map(Value::as_str).find_map(|t| {
                let rest = t.strip_prefix("forge::")?;
                let (chapter, id) = rest.rsplit_once("::")?;
                Some(format!("{chapter}/{id}"))
            });
            flags.push(Flag {
                note_id,
                source,
                lapses: info["lapses"].as_i64().unwrap_or(0),
                front: strip_html(info["fields"]["Front"]["value"].as_str().unwrap_or("")),
            });
        }
        Ok(flags)
    }

    /// Ask Anki to sync with AnkiWeb.
    pub async fn sync(&self) -> Result<()> {
        self.call("sync", json!({})).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_carry_the_source_card() {
        let card = Card { tags: vec!["crypto".into(), "block ciphers".into()], source: Some("sc-ch4/D7".into()), ..Default::default() };
        assert_eq!(note_tags(&card), vec!["crypto", "block_ciphers", "forge", "forge::sc-ch4::D7"]);
    }

    #[test]
    fn strips_markup_for_comparison() {
        assert_eq!(strip_html("<div style=\"x\"><p>Why is <code>a &lt; b</code>\n true?</p></div>"), "Why is a < b true?");
    }

    #[tokio::test]
    async fn unreachable_anki_is_reported_plainly() {
        let anki = Anki::new("http://127.0.0.1:9");
        assert!(!anki.available().await);
        let err = anki.decks().await.unwrap_err().to_string();
        assert!(err.contains("Anki is not reachable"), "{err}");
    }
}
