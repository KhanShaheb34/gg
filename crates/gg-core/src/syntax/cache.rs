//! Lines already coloured, kept for the session: by the file's content (a blob's id, or a hash
//! of what was read from the disk) and its language, so going back to a file is instant. Held
//! to a bound (entries and bytes); the one used longest ago goes first.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// Which content: a blob by its id, or bytes read from the disk by their hash and length.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Content {
    Blob(String),
    Bytes(u64, usize),
}

impl Content {
    /// `bytes` by their hash (the same each run: SipHash with fixed keys).
    pub(crate) fn of_bytes(bytes: &[u8]) -> Self {
        #[allow(deprecated)]
        let mut h = std::hash::SipHasher::new();
        bytes.hash(&mut h);
        Self::Bytes(h.finish(), bytes.len())
    }
}

/// A file's lines coloured: `lines[n - 1]` for line `n`, `None` for one not coloured.
pub(crate) type Lines = Vec<Option<Box<str>>>;

/// How many files the session keeps at most, and how many bytes of tokens.
const MAX_ENTRIES: usize = 96;
const MAX_BYTES: usize = 8 * 1024 * 1024;

type Key = (Content, &'static str);

/// Coloured lines by content and language, the least recently used dropped past the bound.
pub(crate) struct Cache {
    entries: HashMap<Key, (Arc<Lines>, u64)>,
    bytes: usize,
    clock: u64,
    max_entries: usize,
    max_bytes: usize,
}

fn weight(lines: &Lines) -> usize {
    lines
        .iter()
        .map(|l| 16 + l.as_ref().map_or(0, |t| t.len()))
        .sum::<usize>()
        + 64
}

impl Cache {
    pub(crate) fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            bytes: 0,
            clock: 0,
            max_entries,
            max_bytes,
        }
    }

    /// The lines of `content` in `syntax` coloured so far, if any.
    pub(crate) fn get(&mut self, content: &Content, syntax: &'static str) -> Option<Arc<Lines>> {
        self.clock += 1;
        let now = self.clock;
        let entry = self.entries.get_mut(&(content.clone(), syntax))?;
        entry.1 = now;
        Some(entry.0.clone())
    }

    /// Keeps `lines` for `content` in `syntax`, with what was kept for it before.
    pub(crate) fn put(&mut self, content: Content, syntax: &'static str, lines: Lines) {
        self.clock += 1;
        let now = self.clock;
        let key = (content, syntax);
        let merged = match self.entries.remove(&key) {
            Some((old, _)) => {
                self.bytes = self.bytes.saturating_sub(weight(&old));
                let mut merged = (*old).clone();
                if merged.len() < lines.len() {
                    merged.resize(lines.len(), None);
                }
                for (i, l) in lines.into_iter().enumerate() {
                    if l.is_some() {
                        merged[i] = l;
                    }
                }
                merged
            }
            None => lines,
        };
        let w = weight(&merged);
        if w > self.max_bytes {
            return;
        }
        self.bytes += w;
        self.entries.insert(key, (Arc::new(merged), now));
        while self.entries.len() > self.max_entries || self.bytes > self.max_bytes {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some((gone, _)) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(weight(&gone));
            }
        }
    }

    /// How many files it keeps, and their weight in bytes.
    #[cfg(test)]
    pub(crate) fn size(&self) -> (usize, usize) {
        (self.entries.len(), self.bytes)
    }
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// The session's cache.
pub(crate) fn with<T>(f: impl FnOnce(&mut Cache) -> T) -> T {
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(|| Cache::new(MAX_ENTRIES, MAX_BYTES)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(n: usize, text: &str) -> Lines {
        (0..n).map(|_| Some(text.into())).collect()
    }

    #[test]
    fn kept_by_content_and_language_and_merged() {
        let mut c = Cache::new(10, 1 << 20);
        let blob = Content::Blob("a".repeat(40));
        assert!(c.get(&blob, "Rust").is_none());
        c.put(blob.clone(), "Rust", vec![Some("c3".into()), None]);
        assert!(c.get(&blob, "TypeScript").is_none());
        c.put(
            blob.clone(),
            "Rust",
            vec![None, Some("d2".into()), Some("".into())],
        );
        let got = c.get(&blob, "Rust").unwrap();
        assert_eq!(
            *got,
            vec![Some("c3".into()), Some("d2".into()), Some("".into())]
        );
        assert_eq!(Content::of_bytes(b"x"), Content::of_bytes(b"x"));
        assert_ne!(Content::of_bytes(b"x"), Content::of_bytes(b"y"));
    }

    #[test]
    fn held_to_its_bound_the_least_recently_used_going_first() {
        let mut c = Cache::new(3, 1 << 20);
        let k = |i: u8| Content::Blob(format!("{i}"));
        for i in 0..3 {
            c.put(k(i), "Rust", lines(2, "c1"));
        }
        // 0 is used again: 1 is now the oldest.
        assert!(c.get(&k(0), "Rust").is_some());
        c.put(k(3), "Rust", lines(2, "c1"));
        assert_eq!(c.size().0, 3);
        assert!(c.get(&k(1), "Rust").is_none());
        assert!(c.get(&k(0), "Rust").is_some());
        // By bytes: a few large entries push the old ones out; one past the bound is not kept.
        let mut c = Cache::new(100, 4_000);
        for i in 0..10 {
            c.put(k(i), "Rust", lines(50, "c1"));
            assert!(c.size().1 <= 4_000);
        }
        assert!(c.size().0 < 10);
        assert!(c.get(&k(9), "Rust").is_some());
        c.put(k(42), "Rust", lines(1_000, "c1"));
        assert!(c.get(&k(42), "Rust").is_none());
        assert!(c.size().1 <= 4_000);
    }
}
