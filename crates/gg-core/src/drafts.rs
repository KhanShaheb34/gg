//! What the user was writing, kept across a quit or an update: a commit message per worktree,
//! a pull request's title and description per branch, a reply or a comment per pull request
//! thread. Kept in `<config_dir>/drafts.json` (gg's own folder: never in a repository), by a
//! key the UI makes of what each is for, so a draft comes back only for the same target.
//!
//! Small and short-lived by rule: a draft longer than [`MAX_TEXT`] bytes is cut there, at most
//! [`MAX_DRAFTS`] are kept (the oldest goes first), and one untouched for [`MAX_AGE_MS`] is
//! dropped when the file is read. An empty text takes the draft away (sent, committed or
//! discarded). The file is read leniently (what cannot be read is left out) and written
//! atomically (a temp file renamed over it).

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, ErrorCode, Result};

const FILE_NAME: &str = "drafts.json";
/// Longest draft kept, bytes (cut at a character's boundary).
pub const MAX_TEXT: usize = 64 * 1024;
/// Most drafts kept.
pub const MAX_DRAFTS: usize = 200;
/// Longest key (what a draft is for).
pub const MAX_KEY: usize = 2048;
/// A draft untouched this long is dropped: 30 days.
pub const MAX_AGE_MS: i64 = 30 * 24 * 3600 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    text: String,
    /// When it was last written, unix ms.
    at: i64,
}

/// The drafts, as kept.
pub struct Drafts {
    dir: PathBuf,
    data: Mutex<BTreeMap<String, Entry>>,
}

/// `text` cut to at most `max` bytes, at a character's boundary.
fn capped(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

impl Drafts {
    /// Reads `<config_dir>/drafts.json` (none: no drafts), dropping those older than
    /// [`MAX_AGE_MS`] at `now_ms` and what cannot be read.
    pub fn load(config_dir: &Path, now_ms: i64) -> Self {
        let mut data = BTreeMap::new();
        if let Ok(bytes) = fs::read(config_dir.join(FILE_NAME))
            && let Ok(Value::Object(top)) = serde_json::from_slice::<Value>(&bytes)
        {
            for (key, value) in top {
                let Ok(entry) = serde_json::from_value::<Entry>(value) else {
                    continue;
                };
                if key.len() > MAX_KEY || entry.text.is_empty() || now_ms - entry.at > MAX_AGE_MS {
                    continue;
                }
                let text = capped(&entry.text, MAX_TEXT).to_owned();
                data.insert(key, Entry { text, at: entry.at });
            }
        }
        let drafts = Self {
            dir: config_dir.to_path_buf(),
            data: Mutex::new(data),
        };
        drafts.trim();
        drafts
    }

    /// Every draft kept, by key.
    pub fn all(&self) -> BTreeMap<String, String> {
        self.lock()
            .iter()
            .map(|(k, e)| (k.clone(), e.text.clone()))
            .collect()
    }

    /// Keeps `text` as the draft for `key` at `now_ms` (cut to [`MAX_TEXT`]); an empty text
    /// takes it away. Written at once.
    pub fn set(&self, key: &str, text: &str, now_ms: i64) -> Result<()> {
        if key.is_empty() || key.len() > MAX_KEY {
            return Err(CoreError::new(
                ErrorCode::BadRequest,
                "A draft needs a key of at most 2048 bytes.",
            ));
        }
        let mut data = self.lock();
        let before = data.clone();
        if text.is_empty() {
            if data.remove(key).is_none() {
                return Ok(());
            }
        } else {
            data.insert(
                key.to_owned(),
                Entry {
                    text: capped(text, MAX_TEXT).to_owned(),
                    at: now_ms,
                },
            );
        }
        Self::trim_map(&mut data);
        if let Err(e) = self.write(&data) {
            *data = before;
            return Err(CoreError::new(ErrorCode::Io, "Could not keep the draft")
                .with_detail(e.to_string()));
        }
        Ok(())
    }

    fn trim(&self) {
        Self::trim_map(&mut self.lock());
    }

    /// At most [`MAX_DRAFTS`]: the oldest go first.
    fn trim_map(data: &mut BTreeMap<String, Entry>) {
        while data.len() > MAX_DRAFTS {
            let oldest = data
                .iter()
                .min_by_key(|(_, e)| e.at)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => data.remove(&k),
                None => break,
            };
        }
    }

    fn write(&self, data: &BTreeMap<String, Entry>) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(FILE_NAME);
        if data.is_empty() {
            return match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let json = serde_json::to_vec(data).map_err(std::io::Error::other)?;
        let tmp = self
            .dir
            .join(format!("{FILE_NAME}.{}.tmp", std::process::id()));
        let written = (|| {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&json)?;
            file.sync_all()?;
            fs::rename(&tmp, &path)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        written
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Entry>> {
        self.data
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    #[test]
    fn a_draft_is_kept_across_a_restart_and_an_empty_one_goes() {
        let dir = tempfile::tempdir().unwrap();
        let d = Drafts::load(dir.path(), NOW);
        d.set("commit:/w/octo", "Half a message", NOW).unwrap();
        d.set("reply:github.com/octo/cat#31:T1", "Half a reply", NOW)
            .unwrap();
        let again = Drafts::load(dir.path(), NOW + 1000);
        assert_eq!(
            again.all().get("commit:/w/octo").map(String::as_str),
            Some("Half a message")
        );
        again.set("commit:/w/octo", "", NOW + 2000).unwrap();
        let third = Drafts::load(dir.path(), NOW + 3000);
        assert_eq!(third.all().len(), 1);
        third
            .set("reply:github.com/octo/cat#31:T1", "", NOW + 4000)
            .unwrap();
        assert!(!dir.path().join(FILE_NAME).exists(), "no drafts: no file");
    }

    #[test]
    fn old_long_and_unreadable_drafts_are_dropped_or_cut() {
        let dir = tempfile::tempdir().unwrap();
        let long = "é".repeat(MAX_TEXT); // twice MAX_TEXT bytes
        let json = serde_json::json!({
            "old": { "text": "stale", "at": NOW - MAX_AGE_MS - 1 },
            "new": { "text": "fresh", "at": NOW - 1000 },
            "bad": { "text": 7 },
            "long": { "text": long, "at": NOW },
        });
        fs::write(dir.path().join(FILE_NAME), json.to_string()).unwrap();
        let d = Drafts::load(dir.path(), NOW);
        let all = d.all();
        assert_eq!(all.keys().collect::<Vec<_>>(), ["long", "new"]);
        assert!(all["long"].len() <= MAX_TEXT && all["long"].chars().all(|c| c == 'é'));
        // Not JSON at all: none, and nothing fails.
        fs::write(dir.path().join(FILE_NAME), "{{").unwrap();
        assert!(Drafts::load(dir.path(), NOW).all().is_empty());
    }

    #[test]
    fn at_most_max_drafts_the_oldest_going_first() {
        let dir = tempfile::tempdir().unwrap();
        let d = Drafts::load(dir.path(), NOW);
        for i in 0..=MAX_DRAFTS {
            d.set(&format!("k{i:04}"), "x", NOW + i as i64).unwrap();
        }
        let all = d.all();
        assert_eq!(all.len(), MAX_DRAFTS);
        assert!(!all.contains_key("k0000"));
        assert!(d.set("", "x", NOW).is_err());
        assert!(d.set(&"k".repeat(MAX_KEY + 1), "x", NOW).is_err());
    }
}
