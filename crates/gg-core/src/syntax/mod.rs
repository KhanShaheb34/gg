//! Syntax colouring for the diff view: which language a file is, and its lines' tokens, each a
//! class of [`classes::Class`] (never a colour: the UI has one for each class, in both themes).
//!
//! The definitions are gg's own subset of two-face's (the ones the bat project curates):
//! `assets/syntaxes.bin`, written by `examples/syntax_dump.rs` and included in the binary as it
//! is; read once, the first time a file is coloured, never at start-up. Each syntax's own rules
//! are read the first time a file of its language is (syntect keeps them apart for that).
//! Regular expressions are fancy-regex's (pure Rust): one that backtracks too long fails, and
//! syntect reads a failure as no match, so a line always ends.
//!
//! A file is coloured whole from its first line (a diff's lines are fragments: a comment or a
//! string may have started above a hunk), up to the last line a diff needs. On the wire a
//! line's tokens are one string, each token its class's letter and its length in UTF-16 code
//! units (what the UI's strings count): `c14a1d5` is a comment of 14, a plain piece of 1, a
//! keyword of 5. A line with nothing but plain text is the empty string.

mod cache;
pub mod classes;
mod engine;
pub(crate) mod job;
pub mod worker;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use syntect::parsing::{SyntaxReference, SyntaxSet};

/// The definitions, as `examples/syntax_dump.rs` wrote them.
static DUMP: &[u8] = include_bytes!("../../assets/syntaxes.bin");

/// Files above this many bytes stay plain (also what is read of one at most).
pub const MAX_FILE_BYTES: usize = 1024 * 1024;
/// Files above this many lines stay plain.
pub const MAX_FILE_LINES: usize = 20_000;
/// A file with a line longer than this (bytes) stays plain: minified code, data on one line.
pub const MAX_LINE_BYTES: usize = 4_000;

static SET: OnceLock<SyntaxSet> = OnceLock::new();

/// The syntax set, read the first time it is needed.
fn set() -> &'static SyntaxSet {
    SET.get_or_init(|| syntect::dumps::from_binary(DUMP))
}

/// Whether the syntax set has been read (only once a file was coloured).
pub fn is_loaded() -> bool {
    SET.get().is_some()
}

/// The language of the file at `path` (relative, `/`-separated), by its name and extension,
/// then (`first_line`, when given) by its first line: a `#!` line, an editor's modeline.
/// `None` for one gg has no definition for: it stays plain.
pub fn detect(path: &str, first_line: Option<&str>) -> Option<&'static SyntaxReference> {
    let set = set();
    let name = path.rsplit('/').next().unwrap_or(path);
    let by_name = |n: &str| {
        set.find_syntax_by_extension(n)
            .filter(|s| s.name != "Plain Text")
    };
    let lower = name.to_ascii_lowercase();
    // Names and extensions the definitions do not claim themselves.
    let extra = match lower.rsplit_once('.').map(|(_, e)| e) {
        Some("jsx") => Some("TypeScriptReact"),
        Some("mjs" | "cjs") => Some("JavaScript"),
        Some("markdown" | "mdx") => Some("Markdown"),
        Some("htm" | "html") => Some("HTML"),
        _ if lower == "containerfile" || lower.starts_with("dockerfile.") => Some("Dockerfile"),
        _ if lower.ends_with(".dockerfile") => Some("Dockerfile"),
        _ if lower == "gnumakefile" || lower == "makefile" => Some("Makefile"),
        _ => None,
    };
    if let Some(found) = extra.and_then(|n| set.find_syntax_by_name(n)) {
        return Some(found);
    }
    if let Some(found) = by_name(name) {
        return Some(found);
    }
    // The last extension, then the two last (`.d.ts` reads as `.ts`; `.html.erb` is not kept).
    if let Some((_, ext)) = name.rsplit_once('.')
        && !ext.is_empty()
        && let Some(found) = by_name(ext)
    {
        return Some(found);
    }
    let first = first_line?;
    set.find_syntax_by_first_line(first)
        .filter(|s| s.name != "Plain Text")
}

/// Why colouring stopped before it was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// A newer request took its place.
    Cancelled,
    /// It took longer than its budget.
    OverBudget,
    /// The file is past a cap (its size, a line's length), or its definition could not go on.
    Plain,
}

/// When to stop: a time, and a flag a newer request sets.
#[derive(Clone, Copy)]
pub struct Budget<'a> {
    pub deadline: Instant,
    pub cancel: &'a AtomicBool,
}

impl Budget<'_> {
    pub(crate) fn check(&self) -> Result<(), Stopped> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Stopped::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(Stopped::OverBudget);
        }
        Ok(())
    }
}

/// Whether text of these lines may be coloured at all: no line longer than [`MAX_LINE_BYTES`],
/// no more than [`MAX_FILE_LINES`] lines, [`MAX_FILE_BYTES`] in all. The one rule every way to
/// the parser takes (a file read from git or the disk, a pull request's lines from GitHub): text
/// past it stays plain, and nothing of it is parsed.
pub fn within_caps<'a>(lines: impl IntoIterator<Item = &'a str>) -> bool {
    let (mut count, mut bytes) = (0usize, 0usize);
    for line in lines {
        count += 1;
        bytes += line.len() + 1;
        if line.len() > MAX_LINE_BYTES || count > MAX_FILE_LINES || bytes > MAX_FILE_BYTES {
            return false;
        }
    }
    true
}

/// A file's lines as the diff has them: split at LF, a CR before it left out, read lossily (a
/// byte that is not UTF-8 is U+FFFD), as `git::diff` reads a diff's lines. A file with a line
/// longer than [`MAX_LINE_BYTES`], or more than [`MAX_FILE_LINES`] lines, is `None`.
pub fn lines_of(content: &[u8]) -> Option<Vec<String>> {
    if content.is_empty() {
        return Some(Vec::new());
    }
    let body = content.strip_suffix(b"\n").unwrap_or(content);
    let mut out = Vec::new();
    for l in body.split(|&b| b == b'\n') {
        if l.len() > MAX_LINE_BYTES || out.len() >= MAX_FILE_LINES {
            return None;
        }
        out.push(String::from_utf8_lossy(l.strip_suffix(b"\r").unwrap_or(l)).into_owned());
    }
    // Read lossily, a line can grow (each byte that is not UTF-8 is three): the caps again,
    // on the text the parser would get.
    within_caps(out.iter().map(String::as_str)).then_some(out)
}

#[cfg(test)]
mod tests;
