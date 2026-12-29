//! Settings and the layout of the data folder.
//!
//! The data folder is the unit of sync (a git repo). It holds what the learner
//! writes (Markdown), the event log, and `config.json`. Secrets and per-machine
//! state live outside it, under the user's config directory.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

// Each switch is a line of the saved settings file.
#[allow(clippy::struct_excessive_bools)]
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub desired_retention: f32,
    pub maximum_interval: u32,
    /// Learning steps, in minutes, for a topic not yet on a whole-day wait (Anki's default: 1 and 10).
    pub learn_steps: Vec<f32>,
    /// Relearning steps, in minutes, after a miss on a topic that was (Anki's default: 10).
    pub relearn_steps: Vec<f32>,
    /// A card or goal is mastered after passes on this many different days...
    pub mastery_pass_days: usize,
    /// ...with the first and latest pass at least this many days apart.
    pub mastery_span_days: i64,
    /// Schedule a partial answer as a miss instead of FSRS "Hard".
    pub partial_is_lapse: bool,
    /// Spread waits of three days or more by a few days either way, so topics first
    /// answered on one day do not all come back on the same days for ever.
    pub spread_intervals: bool,
    /// 21 values selects FSRS-6, 34 selects FSRS-7.
    pub fsrs_parameters: Vec<f32>,
    pub model: String,
    pub anki_url: String,
    /// Deck used when a card names none.
    pub anki_deck: String,
    pub anki_note_type: String,
    /// Commit and push after each session, pull on start.
    pub auto_sync: bool,
    /// Install a newer release when one is out; it opens the next time.
    pub auto_update: bool,
    pub theme: String,
    /// No blinking, no moving overlays.
    pub reduce_motion: bool,
    /// Settings a later version of the app saved. Kept and written back as they are.
    #[serde(flatten)]
    pub later: std::collections::BTreeMap<String, serde_json::Value>,
}

impl Config {
    /// Read settings one at a time: a value this version cannot use leaves that
    /// one setting at its default and the rest as saved. `None` if the text is
    /// not settings at all. The flag says whether any value was left out.
    pub fn read(text: &str) -> Option<(Self, bool)> {
        if let Ok(cfg) = serde_json::from_str::<Self>(text) {
            return Some((cfg, false));
        }
        let serde_json::Value::Object(saved) = serde_json::from_str(text).ok()? else { return None };
        let serde_json::Value::Object(mut good) = serde_json::to_value(Self::default()).ok()? else { return None };
        for (key, value) in saved {
            let before = good.insert(key.clone(), value);
            if serde_json::from_value::<Self>(serde_json::Value::Object(good.clone())).is_err() {
                match before {
                    Some(v) => good.insert(key, v),
                    None => good.remove(&key),
                };
            }
        }
        Some((serde_json::from_value(serde_json::Value::Object(good)).ok()?, true))
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            desired_retention: 0.95,
            maximum_interval: 365,
            learn_steps: vec![1.0, 10.0],
            relearn_steps: vec![10.0],
            mastery_pass_days: 2,
            mastery_span_days: 0,
            partial_is_lapse: false,
            spread_intervals: true,
            fsrs_parameters: fsrs::FSRS6_DEFAULT_PARAMETERS.to_vec(),
            model: "claude-opus-5-5".to_string(),
            anki_url: "http://127.0.0.1:8765".to_string(),
            anki_deck: "Forge".to_string(),
            anki_note_type: "Basic".to_string(),
            auto_sync: true,
            auto_update: true,
            theme: "dark".to_string(),
            reduce_motion: false,
            later: std::collections::BTreeMap::default(),
        }
    }
}

/// Paths inside one data folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub root: PathBuf,
}

pub const MASTERY_TEMPLATE: &str = "Tags: \n\n## Goals\n\n- I can ...\n\n## Topics\n\n- \n";
/// Whether an excerpt holds any chapter text beyond its title and source lines.
pub fn excerpt_is_blank(text: &str) -> bool {
    text.lines().all(|l| l.trim().is_empty() || l.starts_with("# ") || l.trim_end() == "Source:")
}

pub const EXCERPT_TEMPLATE: &str = "# Title\n\nSource: \n\n";
pub const GOALS_TEMPLATE: &str = "# Drill goals\n\n";
pub const CARDS_TEMPLATE: &str = "Deck: \nTags: \n\n## Front\n\n\n## Back\n\n";

impl Workspace {
    /// Default location: `$FORGE_DATA`, else the OS data dir's `mr_forge_fire`
    /// (`~/.local/share` on Linux, `~/Library/Application Support` on macOS).
    pub fn default_root() -> PathBuf {
        if let Ok(dir) = std::env::var("FORGE_DATA") {
            return PathBuf::from(dir);
        }
        dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("mr_forge_fire")
    }

    /// Open the folder, creating the skeleton on first run.
    pub fn open(root: &Path) -> Result<Self> {
        let ws = Self { root: root.to_path_buf() };
        fs::create_dir_all(ws.log_dir()).with_context(|| format!("creating {}", root.display()))?;
        fs::create_dir_all(ws.chapters_dir())?;
        write_if_missing(&ws.answer(), "")?;
        write_if_missing(&ws.goals(), GOALS_TEMPLATE)?;
        write_if_missing(&ws.cards(), CARDS_TEMPLATE)?;
        if !ws.config_path().exists() {
            ws.save_config(&Config::default())?;
        }
        Ok(ws)
    }

    pub fn log_dir(&self) -> PathBuf {
        self.root.join("log")
    }
    pub fn chapters_dir(&self) -> PathBuf {
        self.root.join("chapters")
    }
    pub fn answer(&self) -> PathBuf {
        self.root.join("ANSWER.md")
    }
    pub fn goals(&self) -> PathBuf {
        self.root.join("GOALS.md")
    }
    pub fn todo(&self) -> PathBuf {
        self.root.join(crate::todo::NAME)
    }
    pub fn cards(&self) -> PathBuf {
        self.root.join("CARDS.md")
    }
    pub fn config_path(&self) -> PathBuf {
        self.root.join("config.json")
    }
    pub fn chapter_dir(&self, slug: &str) -> PathBuf {
        self.chapters_dir().join(slug)
    }
    pub fn mastery(&self, slug: &str) -> PathBuf {
        self.chapter_dir(slug).join("MASTERY.md")
    }
    pub fn excerpt(&self, slug: &str) -> PathBuf {
        self.chapter_dir(slug).join("EXCERPT.md")
    }
    pub fn confusions(&self, slug: &str) -> PathBuf {
        self.chapter_dir(slug).join(crate::confusions::NAME)
    }
    /// How many confusions each chapter still has open; chapters with none are left out.
    pub fn confused(&self) -> std::collections::BTreeMap<String, usize> {
        self.chapters()
            .into_iter()
            .filter_map(|c| {
                let open = std::fs::read_to_string(self.confusions(&c)).map_or(0, |t| crate::confusions::counts(&t).0);
                (open > 0).then_some((c, open))
            })
            .collect()
    }

    pub fn config(&self) -> Config {
        fs::read_to_string(self.config_path()).ok().and_then(|s| Config::read(&s)).map_or_default(|(cfg, _)| cfg)
    }

    /// Settings that cannot be read are set aside, so the next save does not
    /// silently bury them. Each setting that can still be used is kept; the
    /// others go back to their defaults. Returns true if anything was set aside.
    /// Settings this version does not know (from a later one) are not damage:
    /// they stay in the file untouched.
    pub fn repair_config(&self) -> Result<bool> {
        let path = self.config_path();
        let Ok(bytes) = fs::read(&path) else { return Ok(false) };
        let kept = match Config::read(&String::from_utf8_lossy(&bytes)) {
            Some((_, false)) => return Ok(false),
            Some((cfg, true)) => cfg,
            None => Config::default(),
        };
        crate::safe::write_atomic(&self.root.join("config.damaged.json"), &bytes)?;
        self.save_config(&kept)?;
        Ok(true)
    }

    pub fn save_config(&self, cfg: &Config) -> Result<()> {
        crate::safe::write_atomic(&self.config_path(), serde_json::to_string_pretty(cfg)? + "\n")?;
        Ok(())
    }

    /// Chapter slugs, alphabetical.
    pub fn chapters(&self) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(self.chapters_dir())
            .into_iter()
            .flatten()
            .filter_map(std::result::Result::ok)
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        out.sort();
        out
    }

    /// Whether a chapter has the text its topics are checked against.
    pub fn has_text(&self, slug: &str) -> bool {
        fs::read_to_string(self.excerpt(slug)).is_ok_and(|t| !excerpt_is_blank(&t))
    }

    /// Chapters whose text is missing or blank. Their topics cannot be checked, so they are not asked.
    pub fn without_text(&self) -> std::collections::BTreeSet<String> {
        self.chapters().into_iter().filter(|c| !self.has_text(c)).collect()
    }

    /// Create a chapter with blank MASTERY and EXCERPT files; existing files are kept.
    /// Create a chapter from the title the learner typed.
    pub fn create_chapter(&self, title: &str) -> Result<()> {
        let slug = slugify(title);
        anyhow::ensure!(!slug.is_empty(), "chapter name is empty");
        fs::create_dir_all(self.chapter_dir(&slug))?;
        write_if_missing(&self.mastery(&slug), MASTERY_TEMPLATE)?;
        write_if_missing(&self.excerpt(&slug), &EXCERPT_TEMPLATE.replacen("Title", title.trim(), 1))?;
        Ok(())
    }

    /// First heading of the chapter's excerpt, else the slug.
    pub fn chapter_title(&self, slug: &str) -> String {
        fs::read_to_string(self.excerpt(slug))
            .ok()
            .and_then(|t| {
                t.lines()
                    .find_map(|l| l.strip_prefix("# ").map(|s| s.trim().to_string()))
                    .map(|s| s.trim_matches(['<', '>']).trim().to_string())
                    // A heading still holding template text is not a title.
                    .filter(|s| !s.is_empty() && s != "Title" && !s.starts_with("Title of book"))
            })
            .unwrap_or_else(|| {
                // No title written yet: the name the chapter was created with, readable.
                let mut name = slug.replace('-', " ");
                if let Some(first) = name.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                name
            })
    }
}

fn write_if_missing(path: &Path, content: &str) -> Result<()> {
    if !path.exists() {
        crate::safe::write_atomic(path, content)?;
    }
    Ok(())
}

pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Per-machine state kept outside the synced folder.
pub struct Local;

impl Local {
    pub fn dir() -> PathBuf {
        // Named outright: for tests on systems where the settings folder cannot be moved.
        if let Some(dir) = std::env::var_os("FORGE_LOCAL").filter(|d| !d.is_empty()) {
            return PathBuf::from(dir);
        }
        // On Windows what belongs to this computer alone goes in the local app data, which
        // does not follow the person from computer to computer as the roaming one can.
        #[cfg(windows)]
        if let Some(local) = dirs::data_local_dir() {
            return local.join("mr_forge_fire-local");
        }
        let config = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        // On macOS the config and data directories are the same
        // (~/Library/Application Support), so per-machine state would land in
        // the synced data folder and leak between computers (the `device` id
        // names each machine's log file). Keep it in a sibling folder instead.
        if Some(&config) == dirs::data_dir().as_ref() {
            return config.join("mr_forge_fire-local");
        }
        config.join("mr_forge_fire")
    }

    /// Stable random id for this machine's log file.
    pub fn device_id() -> String {
        let path = Self::dir().join("device");
        if let Ok(id) = fs::read_to_string(&path) {
            let id = id.trim().to_string();
            if !id.is_empty() {
                return id;
            }
        }
        let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let _ = fs::create_dir_all(Self::dir());
        let _ = crate::safe::write_atomic(&path, &id);
        id
    }

    pub fn get(name: &str) -> Option<String> {
        fs::read_to_string(Self::dir().join(name)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }

    pub fn set(name: &str, value: &str) {
        let _ = fs::create_dir_all(Self::dir());
        let _ = crate::safe::write_atomic(&Self::dir().join(name), value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_settings_are_set_aside_not_buried() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::open(dir.path()).unwrap();
        assert!(!ws.repair_config().unwrap());
        fs::write(ws.config_path(), "{ \"model\": \"claude-op").unwrap();
        assert!(ws.repair_config().unwrap());
        assert_eq!(ws.config().model, Config::default().model);
        assert!(fs::read_to_string(dir.path().join("config.damaged.json")).unwrap().contains("claude-op"));
        assert!(!ws.repair_config().unwrap());
    }

    #[test]
    fn opens_and_creates_chapters() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::open(dir.path()).unwrap();
        assert!(ws.answer().exists() && ws.goals().exists() && ws.config_path().exists());
        ws.create_chapter("OSTEP 36: I/O Devices").unwrap();
        assert_eq!(ws.chapters(), vec!["ostep-36-i-o-devices"]);
        assert_eq!(ws.chapter_title("ostep-36-i-o-devices"), "OSTEP 36: I/O Devices");
        fs::remove_file(ws.excerpt("ostep-36-i-o-devices")).unwrap();
        assert_eq!(ws.chapter_title("ostep-36-i-o-devices"), "Ostep 36 i o devices");
        fs::write(ws.excerpt("ostep-36-i-o-devices"), "# I/O Devices\n\nSource: OSTEP\n").unwrap();
        assert_eq!(ws.chapter_title("ostep-36-i-o-devices"), "I/O Devices");
        assert_eq!(ws.config().desired_retention, 0.95);
    }

    #[test]
    fn settings_from_a_later_version_are_kept_and_written_back() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::open(dir.path()).unwrap();
        fs::write(ws.config_path(), r#"{"desired_retention":0.9,"theme":"light","review_order":"hardest first","panes":{"left":2}}"#).unwrap();
        // Not damage: nothing is set aside, nothing reset.
        assert!(!ws.repair_config().unwrap());
        assert!(!dir.path().join("config.damaged.json").exists());
        let mut cfg = ws.config();
        assert_eq!((cfg.desired_retention, cfg.theme.as_str()), (0.9, "light"));
        cfg.theme = "dark".into();
        ws.save_config(&cfg).unwrap();
        let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(ws.config_path()).unwrap()).unwrap();
        assert_eq!(saved["review_order"], "hardest first");
        assert_eq!(saved["panes"]["left"], 2);
        assert_eq!(saved["theme"], "dark");
    }

    #[test]
    fn one_unusable_setting_does_not_reset_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::open(dir.path()).unwrap();
        fs::write(ws.config_path(), r#"{"desired_retention":0.9,"maximum_interval":"a year","anki_deck":"Mine"}"#).unwrap();
        assert!(ws.repair_config().unwrap());
        let cfg = ws.config();
        assert_eq!((cfg.desired_retention, cfg.anki_deck.as_str(), cfg.maximum_interval), (0.9, "Mine", Config::default().maximum_interval));
        assert!(fs::read_to_string(dir.path().join("config.damaged.json")).unwrap().contains("a year"));
        assert!(!ws.repair_config().unwrap());
    }
}
