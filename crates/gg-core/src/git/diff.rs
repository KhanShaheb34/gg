//! One file's diff, for the diff view: read with git as plain text and parsed here into its
//! header, hunks and lines, never handed to the UI raw.
//!
//! git runs with nothing of the user's or the repository's configuration that would start a
//! program or change the shape of the text: no external diff, no text conversion
//! ([`DIFF_OPTIONS`]), no colour, no pager (the runner's environment), no clean or smudge filter
//! for the working tree's files (`ai::context::no_filters`, used by the caller); the prefixes,
//! rename detection and the submodule format are set on the command line, whatever the
//! configuration says. Paths go after `--`, each as `:(literal)` (a path whose name is not valid
//! UTF-8 is matched by a glob, see [`pathspec`]), so nothing in a name is read as an option or
//! as pathspec magic.
//!
//! What is read is capped ([`Cap`]): past it git is stopped and the file is "too large"; a
//! newer request for the same view stops the older one's git (the runner's [`Stop`]). Text that
//! is not valid UTF-8 is read lossily; a line's CR before its LF is kept apart, as a flag.
//!
//! [`Stop`]: crate::git::runner::Stop

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use tokio::io::AsyncReadExt;

use crate::dto::{DiffBody, DiffHunk, DiffLine, DiffLineKind, EntryStatus, FileDiff};
use crate::error::{CoreError, ErrorCode, Result};
use crate::git::runner::{GitRunner, STOPPED, git_failed};

/// The options every diff is read with: plain text, none of the repository's programs, the
/// same prefixes whatever `diff.noprefix` or `diff.mnemonicPrefix` say, paths from the top
/// (not `diff.relative`), a submodule as its two commits (not `diff.submodule=log`), renames
/// found as the file lists find them, each side's blob by its full id (for its syntax colours).
pub(crate) const DIFF_OPTIONS: [&str; 9] = [
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--no-relative",
    "--submodule=short",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "-M",
    "--full-index",
];

/// How much of a diff gg reads by itself: past either, the file is "too large" (Show anyway).
pub const DIFF_BYTES: usize = 6 * 1024 * 1024;
pub const DIFF_LINES: usize = 100_000;
/// How much Show anyway reads at most: past either, the first part is shown, said to be cut.
pub const DIFF_BYTES_MAX: usize = 32 * 1024 * 1024;
pub const DIFF_LINES_MAX: usize = 400_000;

/// How long git may take to compare one file.
const TIME_LIMIT: Duration = Duration::from_secs(60);

/// git's guess at a binary file, as it makes it: a NUL byte in the first 8000 bytes.
const BINARY_PEEK: usize = 8000;

/// Mode git gives a submodule (a commit in the tree).
const SUBMODULE_MODE: &str = "160000";
/// Mode git gives a symbolic link.
const SYMLINK_MODE: &str = "120000";

/// How much is read: at most `bytes` bytes and `lines` lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cap {
    pub bytes: usize,
    pub lines: usize,
}

impl Cap {
    /// What gg reads by itself, or (`anyway`, the user's Show anyway) at most.
    pub fn of(anyway: bool) -> Self {
        if anyway {
            Self {
                bytes: DIFF_BYTES_MAX,
                lines: DIFF_LINES_MAX,
            }
        } else {
            Self {
                bytes: DIFF_BYTES,
                lines: DIFF_LINES,
            }
        }
    }
}

/// What [`read_capped`] read: the output, cut at the cap when there was more (`over`); git's
/// exit code and stderr (code -1 when git was stopped at the cap).
#[derive(Debug)]
pub(crate) struct Capped {
    pub out: Vec<u8>,
    pub over: bool,
    pub code: i32,
    pub stderr: String,
}

/// Runs git `args` in `cwd` and reads its output up to `cap` (git is stopped past it), with
/// stderr drained alongside; logged as a read, without its output. The runner's Stop (a newer
/// request for the same view) ends git at once, also before it has written anything: then
/// the error is [`STOPPED`]. After [`TIME_LIMIT`] git is stopped and that is an error.
pub(crate) async fn read_capped(
    runner: &GitRunner,
    cwd: &Path,
    args: &[&str],
    cap: Cap,
) -> Result<Capped> {
    let started = Instant::now();
    let _live = runner.live_child();
    if runner.is_stopped() {
        return Err(CoreError::new(ErrorCode::Io, STOPPED));
    }
    let mut child = runner.spawn_stream(cwd, args)?;
    let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(CoreError::new(ErrorCode::Io, "git output was not piped"));
    };
    // stdout and stderr are read together (git blocks on a full pipe); past the cap, stdout is
    // no longer read and git is stopped, so that stderr ends too.
    let read_out = async move {
        let mut out = Vec::new();
        let mut lines = 0usize;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = stdout.read(&mut buf).await?;
            if n == 0 {
                return io::Result::Ok((out, false));
            }
            if take_capped(&mut out, &mut lines, &buf[..n], cap) {
                return Ok((out, true));
            }
        }
    };
    let read_err = async move {
        let mut err = Vec::new();
        let _ = stderr.read_to_end(&mut err).await;
        err
    };
    let both = async { tokio::join!(read_out, read_err) };
    tokio::pin!(both);
    let ended = tokio::select! {
        done = &mut both => Some(Ok(done)),
        () = runner.stopped() => None,
        () = tokio::time::sleep(TIME_LIMIT) => Some(Err(())),
    };
    let (read, err) = match ended {
        Some(Ok(done)) => done,
        stopped_or_late => {
            child.kill_tree();
            let status = child.wait().await;
            let code = status.as_ref().ok().and_then(|s| s.code()).unwrap_or(-1);
            let late = stopped_or_late.is_some();
            let note = if late { "timed out" } else { STOPPED };
            runner.log_stream_done(cwd, args, started, code, note);
            return Err(if late {
                CoreError::new(
                    ErrorCode::GitFailed,
                    format!(
                        "git took more than {} s to compare this file.",
                        TIME_LIMIT.as_secs()
                    ),
                )
            } else {
                CoreError::new(ErrorCode::Io, STOPPED)
            });
        }
    };
    if !matches!(read, Ok((_, false))) {
        // Past the cap, or stdout failed: git is not waited out.
        child.kill_tree();
    }
    let status = child.wait().await;
    let code = status.as_ref().ok().and_then(|s| s.code()).unwrap_or(-1);
    let stderr = String::from_utf8_lossy(&err).into_owned();
    runner.log_stream_done(cwd, args, started, code, &stderr);
    let (out, over) = read.map_err(|e| {
        CoreError::new(ErrorCode::Io, "could not read git output").with_detail(e.to_string())
    })?;
    Ok(Capped {
        out,
        over,
        code: if over { -1 } else { code },
        stderr,
    })
}

/// Adds `chunk` (more of git's output) to `out` (`lines` lines so far) up to `cap`; whether
/// the cap was passed (then `out` ends at it: its bytes, or its last line's newline).
fn take_capped(out: &mut Vec<u8>, lines: &mut usize, chunk: &[u8], cap: Cap) -> bool {
    if chunk.is_empty() {
        return false;
    }
    // Every line allowed is read: anything more is past the cap.
    let left = cap.lines.saturating_sub(*lines);
    if left == 0 {
        return true;
    }
    let end = chunk.len().min(cap.bytes.saturating_sub(out.len()));
    let mut seen = 0;
    for (i, &b) in chunk[..end].iter().enumerate() {
        if b == b'\n' {
            seen += 1;
            if seen == left {
                // The last line allowed ends here: more after it in this chunk is past it.
                out.extend_from_slice(&chunk[..=i]);
                *lines = cap.lines;
                return i + 1 < chunk.len();
            }
        }
    }
    *lines += seen;
    out.extend_from_slice(&chunk[..end]);
    end < chunk.len()
}

/// [`read_capped`], failing as git did when it exited with an error (and was not stopped at
/// the cap).
pub(crate) async fn read_checked(
    runner: &GitRunner,
    cwd: &Path,
    args: &[&str],
    cap: Cap,
) -> Result<Capped> {
    let read = read_capped(runner, cwd, args, cap).await?;
    if !read.over && read.code != 0 {
        return Err(git_failed(args, read.code, &read.stderr));
    }
    Ok(read)
}

/// The pathspec that names exactly `path` (relative to the top of the worktree): the path
/// itself as `:(literal)`, nothing in it read as magic or a pattern. A name that was not valid
/// UTF-8 reaches the UI with U+FFFD where its bytes could not be read; such a path is a
/// `:(glob)` with `*` for each run of those (and every other character taken as itself), which
/// may name a few more files: the caller keeps only the one whose name reads the same.
pub(crate) fn pathspec(path: &str) -> String {
    if !path.contains('\u{FFFD}') {
        return format!(":(literal){path}");
    }
    let mut out = String::from(":(glob)");
    let mut in_run = false;
    for c in path.chars() {
        if c == '\u{FFFD}' {
            if !in_run {
                out.push('*');
            }
            in_run = true;
            continue;
        }
        in_run = false;
        if matches!(c, '*' | '?' | '[' | ']' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Whether `path` is a plain path relative to the top of a worktree: not empty, no `..`, not
/// absolute, no NUL. What a diff is asked for must be; anything else is `bad_request`.
pub(crate) fn check_relative(path: &str) -> Result<()> {
    let plain = Path::new(path).components().all(|c| {
        matches!(
            c,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    });
    if path.is_empty() || !plain || path.contains('\0') || path.starts_with('/') {
        return Err(CoreError::new(
            ErrorCode::BadRequest,
            format!("\u{201c}{path}\u{201d} is not a path inside the worktree."),
        ));
    }
    Ok(())
}

/// A full object name: 40 (SHA-1) or 64 (SHA-256) hex digits, nothing git could read as an
/// option or a ref name.
pub(crate) fn is_object_name(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// One file's part of git's patch output, read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Section {
    /// Its path (after a rename or copy), and the one before.
    pub path: String,
    pub old_path: Option<String>,
    pub old_mode: Option<String>,
    pub new_mode: Option<String>,
    pub similarity: Option<u32>,
    pub new_file: bool,
    pub deleted: bool,
    pub renamed: bool,
    pub copied: bool,
    pub binary: bool,
    pub hunks: Vec<DiffHunk>,
    /// Each side's blob, by its id (`index <old>..<new>`): none for a side that is not there.
    pub old_blob: Option<String>,
    pub new_blob: Option<String>,
}

impl Section {
    /// How it changed, as a file list's letter.
    pub fn status(&self) -> EntryStatus {
        if self.new_file {
            EntryStatus::A
        } else if self.deleted {
            EntryStatus::D
        } else if self.renamed {
            EntryStatus::R
        } else if self.copied {
            EntryStatus::C
        } else if matches!((&self.old_mode, &self.new_mode), (Some(a), Some(b)) if kind_of(a) != kind_of(b))
        {
            EntryStatus::T
        } else {
            EntryStatus::M
        }
    }

    /// Lines added and removed.
    pub fn counts(&self) -> (u32, u32) {
        let mut add = 0u32;
        let mut del = 0u32;
        for line in self.hunks.iter().flat_map(|h| &h.lines) {
            match line.kind {
                DiffLineKind::Add => add = add.saturating_add(1),
                DiffLineKind::Del => del = del.saturating_add(1),
                _ => {}
            }
        }
        (add, del)
    }

    /// A submodule on every side it has (added, removed, moved): its two commits are all
    /// there is to show. One made a file, or a file made one, shows its lines.
    pub fn is_submodule(&self) -> bool {
        let modes = [self.old_mode.as_deref(), self.new_mode.as_deref()];
        modes.iter().any(Option::is_some) && modes.iter().flatten().all(|m| *m == SUBMODULE_MODE)
    }

    /// The file's diff: its body read from what was parsed; `truncated` when the output was
    /// cut (shown anyway past the most).
    pub fn into_diff(self, conflicted: bool, truncated: bool) -> FileDiff {
        let status = self.status();
        let (additions, deletions) = self.counts();
        let body = if self.binary {
            DiffBody::Binary
        } else if self.is_submodule() {
            let mut old = None;
            let mut new = None;
            for line in self.hunks.iter().flat_map(|h| &h.lines) {
                let commit = line
                    .text
                    .strip_prefix("Subproject commit ")
                    .map(|c| c.trim().to_owned());
                match line.kind {
                    DiffLineKind::Del => old = commit.or(old),
                    DiffLineKind::Add => new = commit.or(new),
                    _ => {}
                }
            }
            DiffBody::Submodule { old, new }
        } else if self.hunks.is_empty() {
            DiffBody::NoText
        } else {
            DiffBody::Text {
                hunks: self.hunks,
                truncated,
            }
        };
        FileDiff {
            path: self.path,
            old_path: self.old_path,
            status,
            old_mode: self.old_mode,
            new_mode: self.new_mode,
            similarity: self.similarity,
            additions,
            deletions,
            conflicted,
            body,
            syntax: None,
        }
    }
}

/// What kind of entry a mode is: a file (either mode), a link or a submodule.
fn kind_of(mode: &str) -> &str {
    match mode {
        "100644" | "100755" | "100664" => "file",
        other => other,
    }
}

/// Every file's part of `out` (git's patch output: `diff --git` headers, extended header
/// lines, `---`/`+++`, hunks), in order. Output cut in the middle of a line (at a cap) loses
/// that line.
pub(crate) fn parse_patch(out: &[u8]) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut lines = out.split(|&b| b == b'\n').peekable();
    // The last piece is what follows the last newline: nothing, or a line cut short.
    let mut pieces: Vec<&[u8]> = Vec::new();
    while let Some(line) = lines.next() {
        if lines.peek().is_none() {
            break;
        }
        pieces.push(line);
    }
    let mut i = 0;
    while i < pieces.len() {
        let line = pieces[i];
        let Some(rest) = line.strip_prefix(b"diff --git ") else {
            i += 1;
            continue;
        };
        let mut s = Section::default();
        let (a, b) = header_paths(rest);
        s.old_path = a;
        s.path = b.unwrap_or_default();
        i += 1;
        // The extended header, up to the first hunk or the next file.
        while i < pieces.len() {
            let line = pieces[i];
            if line.starts_with(b"@@ ") || line.starts_with(b"diff --git ") {
                break;
            }
            let text = String::from_utf8_lossy(line);
            if let Some(m) = text.strip_prefix("old mode ") {
                s.old_mode = Some(m.trim().to_owned());
            } else if let Some(m) = text.strip_prefix("new mode ") {
                s.new_mode = Some(m.trim().to_owned());
            } else if let Some(m) = text.strip_prefix("new file mode ") {
                s.new_file = true;
                s.new_mode = Some(m.trim().to_owned());
            } else if let Some(m) = text.strip_prefix("deleted file mode ") {
                s.deleted = true;
                s.old_mode = Some(m.trim().to_owned());
            } else if let Some(p) = text.strip_prefix("similarity index ") {
                s.similarity = p.trim().trim_end_matches('%').parse().ok();
            } else if let Some(p) = line.strip_prefix(b"rename from ") {
                s.renamed = true;
                s.old_path = Some(unquote(p));
            } else if let Some(p) = line.strip_prefix(b"rename to ") {
                s.renamed = true;
                s.path = unquote(p);
            } else if let Some(p) = line.strip_prefix(b"copy from ") {
                s.copied = true;
                s.old_path = Some(unquote(p));
            } else if let Some(p) = line.strip_prefix(b"copy to ") {
                s.copied = true;
                s.path = unquote(p);
            } else if let Some(idx) = text.strip_prefix("index ") {
                // `index <old>..<new> <mode>`: the mode when it did not change.
                let ids = idx.split(' ').next().unwrap_or_default();
                if let Some((old, new)) = ids.split_once("..") {
                    let blob = |id: &str| {
                        (is_object_name(id) && id.bytes().any(|b| b != b'0')).then(|| id.to_owned())
                    };
                    s.old_blob = blob(old);
                    s.new_blob = blob(new);
                }
                if let Some((_, mode)) = idx.split_once(' ') {
                    let mode = mode.trim().to_owned();
                    s.old_mode.get_or_insert_with(|| mode.clone());
                    s.new_mode.get_or_insert(mode);
                }
            } else if text.starts_with("Binary files ") || text.starts_with("GIT binary patch") {
                s.binary = true;
            } else if let Some(p) = line.strip_prefix(b"--- ") {
                if p != b"/dev/null" {
                    let p = unquote(p);
                    s.old_path
                        .get_or_insert_with(|| p.strip_prefix("a/").unwrap_or(&p).to_owned());
                }
            } else if let Some(p) = line.strip_prefix(b"+++ ")
                && p != b"/dev/null"
                && s.path.is_empty()
            {
                let p = unquote(p);
                s.path = p.strip_prefix("b/").unwrap_or(&p).to_owned();
            }
            i += 1;
        }
        // The hunks, up to the next file.
        let (hunks, next) = parse_hunks_from(&pieces, i);
        s.hunks = hunks;
        i = next;
        if s.path.is_empty() {
            s.path = s.old_path.clone().unwrap_or_default();
        }
        // Only a rename or a copy names a path before; otherwise it is the same path.
        if !(s.renamed || s.copied) {
            s.old_path = None;
        }
        sections.push(s);
    }
    sections
}

/// The hunks of a patch without file headers, as GitHub gives a pull request's file: `@@`
/// lines and the lines under them. Output that ends without a newline keeps its last line.
pub(crate) fn parse_hunks(text: &str) -> Vec<DiffHunk> {
    let mut pieces: Vec<&[u8]> = text.as_bytes().split(|&b| b == b'\n').collect();
    if pieces.last().is_some_and(|l| l.is_empty()) {
        pieces.pop();
    }
    parse_hunks_from(&pieces, 0).0
}

/// The hunks starting at `pieces[i]`, up to the next `diff --git` line (or the end); also
/// where they ended.
fn parse_hunks_from(pieces: &[&[u8]], mut i: usize) -> (Vec<DiffHunk>, usize) {
    let mut hunks: Vec<DiffHunk> = Vec::new();
    let mut old = 0u32;
    let mut new = 0u32;
    while i < pieces.len() {
        let line = pieces[i];
        if line.starts_with(b"diff --git ") {
            break;
        }
        if line.starts_with(b"@@ ") {
            if let Some(h) = hunk_header(line) {
                old = h.old_start;
                new = h.new_start;
                hunks.push(h);
            }
            i += 1;
            continue;
        }
        let Some(hunk) = hunks.last_mut() else {
            i += 1;
            continue;
        };
        let (kind, body) = match line.first() {
            Some(b'+') => (DiffLineKind::Add, &line[1..]),
            Some(b'-') => (DiffLineKind::Del, &line[1..]),
            Some(b' ') => (DiffLineKind::Context, &line[1..]),
            Some(b'\\') => (DiffLineKind::Note, &line[1..]),
            // An empty context line (`diff.suppressBlankEmpty`).
            None => (DiffLineKind::Context, line),
            Some(_) => {
                i += 1;
                continue;
            }
        };
        let (body, cr) = match body.strip_suffix(b"\r") {
            Some(b) if kind != DiffLineKind::Note => (b, true),
            _ => (body, false),
        };
        let text = String::from_utf8_lossy(body);
        let (o, n) = match kind {
            DiffLineKind::Context => (Some(old), Some(new)),
            DiffLineKind::Del => (Some(old), None),
            DiffLineKind::Add => (None, Some(new)),
            DiffLineKind::Note => (None, None),
        };
        match kind {
            DiffLineKind::Context => {
                old = old.saturating_add(1);
                new = new.saturating_add(1);
            }
            DiffLineKind::Del => old = old.saturating_add(1),
            DiffLineKind::Add => new = new.saturating_add(1),
            DiffLineKind::Note => {}
        }
        hunk.lines.push(DiffLine {
            kind,
            old: o,
            new: n,
            text: if kind == DiffLineKind::Note {
                text.trim().to_owned()
            } else {
                text.into_owned()
            },
            cr,
        });
        i += 1;
    }
    (hunks, i)
}

/// `@@ -a[,b] +c[,d] @@[ function]`, read; `None` when it is not one.
fn hunk_header(line: &[u8]) -> Option<DiffHunk> {
    let text = String::from_utf8_lossy(line);
    let rest = text.strip_prefix("@@ -")?;
    let (ranges, header) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |r: &str| -> Option<(u32, u32)> {
        match r.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((r.parse().ok()?, 1)),
        }
    };
    let (old_start, old_lines) = range(old)?;
    let (new_start, new_lines) = range(new)?;
    Some(DiffHunk {
        old_start,
        old_lines,
        new_start,
        new_lines,
        header: header.trim().to_owned(),
        lines: Vec::new(),
    })
}

/// The two paths of `diff --git <a> <b>` (`rest`), without their `a/` and `b/`: quoted ones
/// unquoted; unquoted ones split where the line reads `a/X b/X` (the same path twice, as for
/// every change but a rename or a copy, whose paths the header lines after give).
fn header_paths(rest: &[u8]) -> (Option<String>, Option<String>) {
    let strip = |p: String, prefix: &str| p.strip_prefix(prefix).map(str::to_owned).unwrap_or(p);
    if rest.first() == Some(&b'"') {
        let (a, after) = quoted(rest);
        let after = after.strip_prefix(b" ").unwrap_or(after);
        let b = if after.first() == Some(&b'"') {
            quoted(after).0
        } else {
            String::from_utf8_lossy(after).into_owned()
        };
        return (Some(strip(a, "a/")), Some(strip(b, "b/")));
    }
    // `a/X "b/Y"`: only the second quoted.
    if let Some(at) = rest.windows(2).position(|w| w == b" \"") {
        let a = String::from_utf8_lossy(&rest[..at]).into_owned();
        let b = quoted(&rest[at + 1..]).0;
        return (Some(strip(a, "a/")), Some(strip(b, "b/")));
    }
    let n = rest.len();
    if n >= 5 && (n - 5).is_multiple_of(2) {
        let half = (n - 5) / 2;
        let (a, b) = (&rest[2..2 + half], &rest[5 + half..]);
        if rest.starts_with(b"a/") && &rest[2 + half..5 + half] == b" b/" && a == b {
            let p = String::from_utf8_lossy(a).into_owned();
            return (Some(p.clone()), Some(p));
        }
    }
    (None, None)
}

/// A path as git writes it in a header: C-quoted (`"a\tb"`, octal for other bytes) when it
/// has to be, else as it is; read lossily.
fn unquote(p: &[u8]) -> String {
    if p.first() == Some(&b'"') {
        quoted(p).0
    } else {
        String::from_utf8_lossy(p).into_owned()
    }
}

/// The C-quoted string at the start of `p` (which starts with `"`), unquoted, and what follows
/// its closing quote.
fn quoted(p: &[u8]) -> (String, &[u8]) {
    let mut out: Vec<u8> = Vec::new();
    let mut i = 1;
    while i < p.len() {
        match p[i] {
            b'"' => return (String::from_utf8_lossy(&out).into_owned(), &p[i + 1..]),
            b'\\' if i + 1 < p.len() => {
                let c = p[i + 1];
                i += 2;
                match c {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'a' => out.push(0x07),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0c),
                    b'v' => out.push(0x0b),
                    b'0'..=b'7' => {
                        let mut v = u32::from(c - b'0');
                        let mut k = 0;
                        while k < 2 && i < p.len() && (b'0'..=b'7').contains(&p[i]) {
                            v = v * 8 + u32::from(p[i] - b'0');
                            i += 1;
                            k += 1;
                        }
                        out.push((v & 0xff) as u8);
                    }
                    other => out.push(other),
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    (String::from_utf8_lossy(&out).into_owned(), &[])
}

/// An untracked file's diff, from its bytes (`content`, read up to the cap: `over` when the
/// file is longer) and whether it is a symbolic link (its target is what it holds): every line
/// added, numbered from 1; binary when git would say so; a note when it does not end in a
/// newline. Past the cap it is too large (`size` in bytes) unless shown anyway (`anyway`),
/// then what was read is shown, said to be cut.
pub(crate) fn untracked_diff(
    path: &str,
    content: &[u8],
    link: bool,
    size: u64,
    over: bool,
    anyway: bool,
) -> FileDiff {
    let mut diff = FileDiff {
        path: path.to_owned(),
        old_path: None,
        status: EntryStatus::Untracked,
        old_mode: None,
        new_mode: Some(if link { SYMLINK_MODE } else { "100644" }.to_owned()),
        similarity: None,
        additions: 0,
        deletions: 0,
        conflicted: false,
        body: DiffBody::NoText,
        syntax: None,
    };
    if content[..content.len().min(BINARY_PEEK)].contains(&0) {
        diff.body = DiffBody::Binary;
        return diff;
    }
    let cap = Cap::of(anyway);
    // Its lines: one per newline, and a last one without its newline.
    let line_count = content.iter().filter(|&&b| b == b'\n').count()
        + usize::from(!content.is_empty() && !content.ends_with(b"\n"));
    let lines_over = line_count > cap.lines;
    if (over || lines_over) && !anyway {
        diff.body = DiffBody::TooLarge {
            size: Some(size),
            can_show: true,
        };
        return diff;
    }
    if content.is_empty() {
        return diff;
    }
    let mut lines: Vec<DiffLine> = Vec::new();
    let ends_in_newline = content.ends_with(b"\n");
    let cut = over || lines_over;
    // The lines kept, never more than the most (a file of blank lines is not split whole):
    // without a last line cut short at the cap (one without its newline when the file is cut).
    let keep = (line_count - usize::from(cut && !ends_in_newline)).min(cap.lines);
    for (i, piece) in content.split(|&b| b == b'\n').take(keep).enumerate() {
        let (body, cr) = match piece.strip_suffix(b"\r") {
            Some(b) => (b, true),
            None => (piece, false),
        };
        lines.push(DiffLine {
            kind: DiffLineKind::Add,
            old: None,
            new: Some(u32::try_from(i + 1).unwrap_or(u32::MAX)),
            text: String::from_utf8_lossy(body).into_owned(),
            cr,
        });
    }
    let n = u32::try_from(lines.len()).unwrap_or(u32::MAX);
    if !ends_in_newline && !cut {
        lines.push(DiffLine {
            kind: DiffLineKind::Note,
            old: None,
            new: None,
            text: "No newline at end of file".to_owned(),
            cr: false,
        });
    }
    diff.additions = n;
    diff.body = DiffBody::Text {
        hunks: vec![DiffHunk {
            old_start: 0,
            old_lines: 0,
            new_start: u32::from(n > 0),
            new_lines: n,
            header: String::new(),
            lines,
        }],
        truncated: cut,
    };
    diff
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `lines` as git writes them, each ending in a newline.
    fn lines(lines: &[&str]) -> Vec<u8> {
        lines
            .iter()
            .flat_map(|l| format!("{l}\n").into_bytes())
            .collect()
    }

    fn kinds(d: &DiffHunk) -> String {
        d.lines
            .iter()
            .map(|l| match l.kind {
                DiffLineKind::Context => ' ',
                DiffLineKind::Add => '+',
                DiffLineKind::Del => '-',
                DiffLineKind::Note => '\\',
            })
            .collect()
    }

    #[test]
    fn a_modified_file_reads_as_hunks_with_both_numbers() {
        let out = lines(&[
            "diff --git a/src/a.rs b/src/a.rs",
            "index 1111111..2222222 100644",
            "--- a/src/a.rs",
            "+++ b/src/a.rs",
            "@@ -1,4 +1,5 @@ fn main() {",
            " one",
            "-two",
            "+TWO",
            "+two and a half",
            " three",
            " four",
            "@@ -20 +21 @@",
            "-x",
            "+y",
        ]);
        let s = parse_patch(&out);
        assert_eq!(s.len(), 1);
        let s = &s[0];
        assert_eq!(s.path, "src/a.rs");
        assert_eq!(s.old_path, None);
        assert_eq!(s.status(), EntryStatus::M);
        assert_eq!(s.old_mode.as_deref(), Some("100644"));
        assert_eq!(s.counts(), (3, 2));
        assert_eq!(s.hunks.len(), 2);
        let h = &s.hunks[0];
        assert_eq!(
            (h.old_start, h.old_lines, h.new_start, h.new_lines),
            (1, 4, 1, 5)
        );
        assert_eq!(h.header, "fn main() {");
        assert_eq!(kinds(h), " -++  ");
        let nums: Vec<(Option<u32>, Option<u32>)> =
            h.lines.iter().map(|l| (l.old, l.new)).collect();
        assert_eq!(
            nums,
            [
                (Some(1), Some(1)),
                (Some(2), None),
                (None, Some(2)),
                (None, Some(3)),
                (Some(3), Some(4)),
                (Some(4), Some(5)),
            ]
        );
        // A count left out is one.
        let h = &s.hunks[1];
        assert_eq!(
            (h.old_start, h.old_lines, h.new_start, h.new_lines),
            (20, 1, 21, 1)
        );
        assert_eq!(h.header, "");
    }

    /// Each side's blob by its full id (`--full-index`); a side that is not there has none.
    #[test]
    fn each_sides_blob_is_read_by_its_full_id() {
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let zero = "0".repeat(40);
        let out = format!(
            "diff --git a/m b/m\nindex {a}..{b} 100644\n--- a/m\n+++ b/m\n@@ -1 +1 @@\n-x\n+y\n\
             diff --git a/n b/n\nnew file mode 100644\nindex {zero}..{b}\n--- /dev/null\n+++ b/n\n@@ -0,0 +1 @@\n+y\n\
             diff --git a/s b/s\nindex 1111111..2222222 100644\n"
        );
        let s = parse_patch(out.as_bytes());
        assert_eq!(s[0].old_blob.as_deref(), Some(a.as_str()));
        assert_eq!(s[0].new_blob.as_deref(), Some(b.as_str()));
        assert_eq!(s[0].old_mode.as_deref(), Some("100644"));
        assert_eq!(s[1].old_blob, None);
        assert_eq!(s[1].new_blob.as_deref(), Some(b.as_str()));
        // Short ids (no --full-index) are not ids to read by.
        assert_eq!(
            (s[2].old_blob.as_deref(), s[2].new_blob.as_deref()),
            (None, None)
        );
    }

    #[test]
    fn no_newline_at_end_is_a_note_and_crlf_a_flag() {
        let out = lines(&[
            "diff --git a/t.txt b/t.txt",
            "index 1..2 100644",
            "--- a/t.txt",
            "+++ b/t.txt",
            "@@ -1,2 +1,2 @@",
            "-one",
            "-MAIN",
            "+one\r",
            "+MAIN",
            "\\ No newline at end of file",
        ]);
        let s = &parse_patch(&out)[0];
        let h = &s.hunks[0];
        assert_eq!(kinds(h), "--++\\");
        assert_eq!(h.lines[2].text, "one");
        assert!(h.lines[2].cr);
        assert!(!h.lines[1].cr);
        assert_eq!(h.lines[4].text, "No newline at end of file");
        assert_eq!((h.lines[4].old, h.lines[4].new), (None, None));
        // Counted lines only.
        assert_eq!(s.counts(), (2, 2));
    }

    #[test]
    fn tabs_trailing_spaces_and_odd_bytes_are_kept_as_text() {
        let out = b"diff --git a/t b/t\n--- a/t\n+++ b/t\n@@ -1 +1 @@\n-\tx = 1\n+\tx = 1  \n@@ -5 +5 @@\n-caf\xe9\n+caf\xc3\xa9\n";
        let s = &parse_patch(out)[0];
        assert_eq!(s.hunks[0].lines[0].text, "\tx = 1");
        assert_eq!(s.hunks[0].lines[1].text, "\tx = 1  ");
        assert_eq!(s.hunks[1].lines[0].text, "caf\u{FFFD}");
        assert_eq!(s.hunks[1].lines[1].text, "café");
    }

    #[test]
    fn a_blank_context_line_without_its_space_is_context() {
        let out = b"diff --git a/t b/t\n--- a/t\n+++ b/t\n@@ -1,3 +1,3 @@\n a\n\n-b\n+c\n";
        let h = &parse_patch(out)[0].hunks[0];
        assert_eq!(kinds(h), "  -+");
        assert_eq!(h.lines[1].text, "");
        assert_eq!((h.lines[1].old, h.lines[1].new), (Some(2), Some(2)));
    }

    #[test]
    fn headers_say_new_deleted_renamed_copied_mode_and_type_changes() {
        let new = parse_patch(
            b"diff --git a/n b/n\nnew file mode 100644\nindex 0000000..1\n--- /dev/null\n+++ b/n\n@@ -0,0 +1 @@\n+x\n",
        );
        assert_eq!(new[0].status(), EntryStatus::A);
        assert_eq!(new[0].new_mode.as_deref(), Some("100644"));
        assert_eq!(new[0].hunks[0].lines[0].new, Some(1));

        let gone = parse_patch(
            b"diff --git a/g b/g\ndeleted file mode 100755\nindex 1..0000000\n--- a/g\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\n",
        );
        assert_eq!(gone[0].status(), EntryStatus::D);
        assert_eq!(gone[0].path, "g");
        assert_eq!(gone[0].old_mode.as_deref(), Some("100755"));

        let renamed = parse_patch(
            b"diff --git a/old name.txt b/new name.txt\nsimilarity index 100%\nrename from old name.txt\nrename to new name.txt\n",
        );
        let r = &renamed[0];
        assert_eq!(r.status(), EntryStatus::R);
        assert_eq!(r.path, "new name.txt");
        assert_eq!(r.old_path.as_deref(), Some("old name.txt"));
        assert_eq!(r.similarity, Some(100));
        assert!(matches!(
            r.clone().into_diff(false, false).body,
            DiffBody::NoText
        ));

        let copied = parse_patch(
            b"diff --git a/a b/c\nsimilarity index 90%\ncopy from a\ncopy to c\nindex 1..2 100644\n--- a/a\n+++ b/c\n@@ -1 +1 @@\n-x\n+y\n",
        );
        assert_eq!(copied[0].status(), EntryStatus::C);
        assert_eq!(copied[0].old_path.as_deref(), Some("a"));

        let mode = parse_patch(b"diff --git a/m b/m\nold mode 100644\nnew mode 100755\n");
        assert_eq!(mode[0].status(), EntryStatus::M);
        assert_eq!(
            (mode[0].old_mode.as_deref(), mode[0].new_mode.as_deref()),
            (Some("100644"), Some("100755"))
        );
        assert!(matches!(
            mode[0].clone().into_diff(false, false).body,
            DiffBody::NoText
        ));

        let typed = parse_patch(
            b"diff --git a/l b/l\nold mode 100644\nnew mode 120000\nindex 1..2\n--- a/l\n+++ b/l\n@@ -1 +1 @@\n-text\n+target\n\\ No newline at end of file\n",
        );
        assert_eq!(typed[0].status(), EntryStatus::T);

        let empty =
            parse_patch(b"diff --git a/e b/e\nnew file mode 100644\nindex 0000000..e69de29\n");
        assert_eq!(empty[0].status(), EntryStatus::A);
        assert!(matches!(
            empty[0].clone().into_diff(false, false).body,
            DiffBody::NoText
        ));
    }

    #[test]
    fn binary_and_submodule_bodies() {
        let bin = parse_patch(
            b"diff --git a/b.png b/b.png\nnew file mode 100644\nindex 0000000..1\nBinary files /dev/null and b/b.png differ\n",
        );
        assert!(matches!(
            bin[0].clone().into_diff(false, false).body,
            DiffBody::Binary
        ));

        let sub = parse_patch(
            b"diff --git a/lib b/lib\nindex aaa..bbb 160000\n--- a/lib\n+++ b/lib\n@@ -1 +1 @@\n-Subproject commit aaaa\n+Subproject commit bbbb-dirty\n",
        );
        let d = sub[0].clone().into_diff(false, false);
        assert_eq!(
            d.body,
            DiffBody::Submodule {
                old: Some("aaaa".into()),
                new: Some("bbbb-dirty".into())
            }
        );
        let added = parse_patch(
            b"diff --git a/lib b/lib\nnew file mode 160000\nindex 0000000..bbb\n--- /dev/null\n+++ b/lib\n@@ -0,0 +1 @@\n+Subproject commit bbbb\n",
        );
        assert_eq!(
            added[0].clone().into_diff(false, false).body,
            DiffBody::Submodule {
                old: None,
                new: Some("bbbb".into())
            }
        );
    }

    #[test]
    fn quoted_paths_are_unquoted() {
        let out = b"diff --git \"a/tab\\there\" \"b/tab\\there\"\nindex 1..2 100644\n--- \"a/tab\\there\"\n+++ \"b/tab\\there\"\n@@ -1 +1 @@\n-a\n+b\n\
diff --git \"a/new\\nline\" \"b/new\\nline\"\nindex 1..2 100644\n--- \"a/new\\nline\"\n+++ \"b/new\\nline\"\n@@ -1 +1 @@\n-a\n+b\n\
diff --git a/plain \"b/caf\\303\\251 \\\"q\\\"\"\nsimilarity index 80%\nrename from plain\nrename to \"caf\\303\\251 \\\"q\\\"\"\n";
        let s = parse_patch(out);
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].path, "tab\there");
        assert_eq!(s[1].path, "new\nline");
        assert_eq!(s[2].path, "café \"q\"");
        assert_eq!(s[2].old_path.as_deref(), Some("plain"));
    }

    #[test]
    fn unquoted_paths_with_spaces_split_in_the_middle() {
        let (a, b) = header_paths(b"a/a file with spaces.txt b/a file with spaces.txt");
        assert_eq!(a.as_deref(), Some("a file with spaces.txt"));
        assert_eq!(b.as_deref(), Some("a file with spaces.txt"));
        // A path holding " b/" itself.
        let (a, _) = header_paths(b"a/x b/y b/x b/y");
        assert_eq!(a.as_deref(), Some("x b/y"));
    }

    #[test]
    fn several_files_in_order_and_a_cut_last_line_dropped() {
        let out = b"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\ndiff --git a/y b/y\n--- a/y\n+++ b/y\n@@ -1,2 +1,2 @@\n-c\n+d\n+cut sho";
        let s = parse_patch(out);
        assert_eq!(
            s.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(),
            ["x", "y"]
        );
        assert_eq!(kinds(&s[1].hunks[0]), "-+");
    }

    #[test]
    fn github_hunks_read_without_a_header() {
        let h = parse_hunks("@@ -1,2 +1,2 @@ class A\n a\n-b\n+c\n\\ No newline at end of file");
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].header, "class A");
        assert_eq!(kinds(&h[0]), " -+\\");
        assert_eq!(h[0].lines[2].new, Some(2));
        assert!(parse_hunks("").is_empty());
        assert!(parse_hunks("not a patch").is_empty());
    }

    #[test]
    fn garbage_does_not_panic() {
        for out in [
            &b"@@ -x +y @@\n+a\n"[..],
            b"diff --git \n",
            b"diff --git \"unterminated\n@@ -1 +1 @@\n",
            b"diff --git a/x b/x\n@@ -4294967295,1 +4294967295,1 @@\n a\n+b\n",
            b"\xff\xfe\n\0\0\n",
            b"diff --git a/q b/q\n--- \"a/\\\n",
        ] {
            let _ = parse_patch(out);
        }
        let _ = parse_hunks("@@ -1 +1 @@\n\\");
    }

    #[test]
    fn pathspecs_are_literal_or_a_glob_for_unreadable_names() {
        assert_eq!(pathspec("-rf *.txt"), ":(literal)-rf *.txt");
        assert_eq!(pathspec(":(glob)x"), ":(literal):(glob)x");
        assert_eq!(
            pathspec("caf\u{FFFD}\u{FFFD}/[a]*.txt"),
            ":(glob)caf*/\\[a\\]\\*.txt"
        );
    }

    #[test]
    fn only_plain_relative_paths_are_taken() {
        for ok in [
            "a.txt",
            "src/a b.rs",
            "-rf",
            ".hidden",
            "a/./b",
            "new\nline",
            "\u{FFFD}",
        ] {
            assert!(check_relative(ok).is_ok(), "{ok:?}");
        }
        for bad in ["", "../x", "a/../../x", "/etc/passwd", "a\0b"] {
            assert!(check_relative(bad).is_err(), "{bad:?}");
        }
        assert!(is_object_name(&"a".repeat(40)));
        assert!(is_object_name(&"0".repeat(64)));
        assert!(!is_object_name("HEAD"));
        assert!(!is_object_name(&format!("-{}", "a".repeat(39))));
    }

    /// A newer request's Stop ends git (and what it started) at once, before it has written
    /// anything; the cap stops it once it has written enough.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_stop_ends_git_at_once_and_the_cap_cuts_its_output() {
        let repo = crate::testutil::TestRepo::new();
        repo.commit("base");
        let runner = GitRunner::detect(crate::git::runner::CommandLog::new())
            .await
            .unwrap();
        let stop = crate::git::runner::Stop::new();
        let stoppable = runner.with_stop(stop.clone());
        let dir = repo.path().to_path_buf();
        let started = Instant::now();
        let task = tokio::spawn(async move {
            read_capped(
                &stoppable,
                &dir,
                &["-c", "alias.slow=!sleep 30", "slow"],
                Cap::of(false),
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        stop.stop();
        let got = tokio::time::timeout(Duration::from_secs(10), task)
            .await
            .expect("ends at once")
            .unwrap();
        assert_eq!(got.unwrap_err().message, STOPPED);
        assert!(started.elapsed() < Duration::from_secs(10));

        // `git log -p` of many commits, cut at a few lines.
        let read = read_capped(
            &runner,
            repo.path(),
            &["log", "--format=%H%n%H%n%H"],
            Cap {
                bytes: 1 << 20,
                lines: 2,
            },
        )
        .await
        .unwrap();
        assert!(read.over);
        assert_eq!(read.out.iter().filter(|&&b| b == b'\n').count(), 2);
        let read = read_capped(
            &runner,
            repo.path(),
            &["log", "--format=%H"],
            Cap {
                bytes: 10,
                lines: 100,
            },
        )
        .await
        .unwrap();
        assert!(read.over);
        assert_eq!(read.out.len(), 10);
    }

    /// Output fed in chunks, as git writes it: what is kept, and whether the cap was passed.
    fn capped(chunks: &[&[u8]], cap: Cap) -> (String, bool) {
        let mut out = Vec::new();
        let mut lines = 0;
        for chunk in chunks {
            if take_capped(&mut out, &mut lines, chunk, cap) {
                return (String::from_utf8(out).unwrap(), true);
            }
        }
        (String::from_utf8(out).unwrap(), false)
    }

    #[test]
    fn the_cap_holds_wherever_a_chunk_ends() {
        let two = Cap {
            bytes: 1 << 20,
            lines: 2,
        };
        // Exactly the most, then the output ends: all of it, not over.
        assert_eq!(capped(&[b"a\nb\n"], two), ("a\nb\n".to_owned(), false));
        // Exactly the most in one chunk, more in the next: nothing of the next.
        assert_eq!(
            capped(&[b"a\nb\n", b"c\nd\n"], two),
            ("a\nb\n".to_owned(), true)
        );
        assert_eq!(capped(&[b"a\nb\n", b"c"], two), ("a\nb\n".to_owned(), true));
        // The most falls inside a chunk.
        assert_eq!(
            capped(&[b"a\n", b"b\nc\n"], two),
            ("a\nb\n".to_owned(), true)
        );
        assert_eq!(capped(&[b"a\nb\nc"], two), ("a\nb\n".to_owned(), true));
        // Bytes.
        let four = Cap {
            bytes: 4,
            lines: 100,
        };
        assert_eq!(capped(&[b"ab", b"cdef"], four), ("abcd".to_owned(), true));
        assert_eq!(capped(&[b"abcd"], four), ("abcd".to_owned(), false));
    }

    #[test]
    fn an_untracked_file_is_every_line_added() {
        let d = untracked_diff("n.txt", b"one\r\ntwo\nthree", false, 15, false, false);
        assert_eq!(d.status, EntryStatus::Untracked);
        assert_eq!(d.additions, 3);
        let DiffBody::Text { hunks, truncated } = &d.body else {
            panic!("{d:?}")
        };
        assert!(!truncated);
        assert_eq!(kinds(&hunks[0]), "+++\\");
        assert!(hunks[0].lines[0].cr);
        assert_eq!(hunks[0].lines[2].new, Some(3));
        assert_eq!((hunks[0].new_start, hunks[0].new_lines), (1, 3));

        assert!(matches!(
            untracked_diff("e", b"", false, 0, false, false).body,
            DiffBody::NoText
        ));
        assert!(matches!(
            untracked_diff("b", b"PK\0\x03", false, 4, false, false).body,
            DiffBody::Binary
        ));
        let link = untracked_diff("l", b"target/dir", true, 10, false, false);
        assert_eq!(link.new_mode.as_deref(), Some("120000"));
        assert_eq!(link.additions, 1);
        // Past the cap: too large, unless shown anyway (then cut, without its partial line).
        assert_eq!(
            untracked_diff("big", b"a\nb\nc", false, 999, true, false).body,
            DiffBody::TooLarge {
                size: Some(999),
                can_show: true
            }
        );
        let shown = untracked_diff("big", b"a\nb\nc", false, 999, true, true);
        let DiffBody::Text { hunks, truncated } = &shown.body else {
            panic!()
        };
        assert!(truncated);
        assert_eq!(kinds(&hunks[0]), "++");
    }

    /// A last line without a newline counts as a line: one past the most is too large.
    #[test]
    fn an_untracked_files_last_line_counts_against_the_most() {
        let exactly = "x\n".repeat(DIFF_LINES);
        assert!(matches!(
            untracked_diff("f", exactly.as_bytes(), false, 1, false, false).body,
            DiffBody::Text {
                truncated: false,
                ..
            }
        ));
        let one_more = format!("{exactly}tail");
        assert!(matches!(
            untracked_diff("f", one_more.as_bytes(), false, 1, false, false).body,
            DiffBody::TooLarge { .. }
        ));
        let exactly_with_tail = format!("{}tail", "x\n".repeat(DIFF_LINES - 1));
        let d = untracked_diff("f", exactly_with_tail.as_bytes(), false, 1, false, false);
        assert_eq!(d.additions as usize, DIFF_LINES);
        // Shown anyway past the most: cut, and said to be.
        let many = format!("{}tail", "x\n".repeat(DIFF_LINES_MAX));
        let d = untracked_diff("f", many.as_bytes(), false, 1, false, true);
        let DiffBody::Text { truncated, .. } = d.body else {
            panic!()
        };
        assert!(truncated);
        assert_eq!(d.additions as usize, DIFF_LINES_MAX);
    }
}
