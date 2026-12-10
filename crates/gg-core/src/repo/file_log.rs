//! `file_history` and `file_blame`: a file's commits and who last changed each of its lines,
//! read-only, for the History and blame sheet.
//!
//! History is `git log --follow` from where the file was looked at (a worktree's HEAD, or a
//! commit): the commits that changed it, newest first, through its renames, each with the
//! name the file had there. Blame is `git blame --porcelain` of the file as it is there (a
//! worktree's file as it is on the disk, its uncommitted lines said to be so; a commit's file
//! as the commit has it). Both parse git's machine-readable output only, are capped, and name
//! their view as a diff does: a newer request for the same view stops the older one's git.
//! A worktree's blame runs with every clean and smudge filter off, as its diff does.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::dto::{BlameBody, BlameCommit, EntryStatus, FileAt, FileBlame, FileCommit, FileHistory};
use crate::error::{CoreError, ErrorCode, Result};
use crate::git::diff::{Cap, check_relative, is_object_name, pathspec, read_capped};
use crate::git::runner::{GitRunner, STOPPED, Stop, git_failed};
use crate::repo::manager::{Repo, RepoManager, canonical, lock};

/// Most commits a file's history lists: past them it says there are more.
pub const HISTORY_COMMITS: usize = 500;
/// Most of a file a blame reads.
pub const BLAME_BYTES: usize = 12 * 1024 * 1024;
pub const BLAME_LINES: usize = 50_000;

/// Between a commit's fields, and before each commit, in the history's format.
const FIELD: char = '\u{1f}';
const RECORD: char = '\u{1e}';
const HISTORY_FORMAT: &str = "--format=%x1e%H%x1f%P%x1f%an%x1f%at%x1f%s%x1f";

impl RepoManager {
    /// The commits that changed `path` (relative to the top of the worktree), newest first, as
    /// seen from `at`, for view `view`. See the module comment.
    ///
    /// `bad_request` for a path that is not plain and relative, a commit that is not a full
    /// object name, or a worktree that is not the repository's; `io` "Stopped." when a newer
    /// request for the same view took its place.
    pub async fn file_history(
        &self,
        repo_id: u32,
        view: &str,
        at: &FileAt,
        path: &str,
    ) -> Result<FileHistory> {
        let repo = self.get(repo_id)?;
        check_relative(path)?;
        let (stop, runner) = take_view(&repo, view);
        let read = async {
            let (cwd, rev) = self.place(repo_id, &repo, at).await?;
            history(&runner, &cwd, &rev, path).await
        }
        .await;
        release_view(&repo, view, &stop);
        read
    }

    /// Who last changed each line of `path` as it is at `at`, for view `view`. See the module
    /// comment. Errors as [`RepoManager::file_history`].
    pub async fn file_blame(
        &self,
        repo_id: u32,
        view: &str,
        at: &FileAt,
        path: &str,
    ) -> Result<FileBlame> {
        let repo = self.get(repo_id)?;
        check_relative(path)?;
        let (stop, runner) = take_view(&repo, view);
        let read = async {
            let (cwd, rev) = self.place(repo_id, &repo, at).await?;
            let commit = matches!(at, FileAt::Commit { .. }).then_some(rev.as_str());
            blame(&runner, &cwd, commit, path).await
        }
        .await;
        release_view(&repo, view, &stop);
        read
    }

    /// Where git runs for `at`, and the revision the file is looked at from: a worktree's
    /// folder and `HEAD`, or the repository and the commit.
    async fn place(&self, repo_id: u32, repo: &Repo, at: &FileAt) -> Result<(PathBuf, String)> {
        match at {
            FileAt::Worktree { worktree } => {
                let snap = self.snapshot(repo_id).await?;
                let target = canonical(worktree);
                let known = snap
                    .worktrees
                    .iter()
                    .any(|w| Path::new(&w.path) == target && !w.bare);
                if !known {
                    return Err(CoreError::new(
                        ErrorCode::BadRequest,
                        format!(
                            "{} is not a worktree of this repository.",
                            worktree.display()
                        ),
                    ));
                }
                if !target.is_dir() {
                    return Err(CoreError::new(
                        ErrorCode::PathMissing,
                        format!(
                            "The worktree {} is gone (its folder is missing).",
                            worktree.display()
                        ),
                    ));
                }
                Ok((target, "HEAD".to_owned()))
            }
            FileAt::Commit { commit } => {
                if !is_object_name(commit) {
                    return Err(CoreError::new(
                        ErrorCode::BadRequest,
                        "A file's history is read from a commit by its full name.",
                    ));
                }
                let worktree = repo.worktree();
                let cwd = if worktree.is_dir() {
                    worktree
                } else {
                    repo.root.clone()
                };
                Ok((cwd, commit.clone()))
            }
        }
    }
}

/// Registers this request as `view`'s newest (an older one's git is stopped) and gives the
/// runner its git runs with.
fn take_view(repo: &Repo, view: &str) -> (Arc<Stop>, GitRunner) {
    let stop = Stop::new();
    if let Some(older) = lock(&repo.diff_views).insert(view.to_owned(), stop.clone()) {
        older.stop();
    }
    let runner = repo.runner.with_stop(stop.clone());
    (stop, runner)
}

/// Lets `view` go, if this request is still its newest.
fn release_view(repo: &Repo, view: &str, stop: &Arc<Stop>) {
    let mut views = lock(&repo.diff_views);
    if views.get(view).is_some_and(|s| Arc::ptr_eq(s, stop)) {
        views.remove(view);
    }
}

async fn history(runner: &GitRunner, cwd: &Path, rev: &str, path: &str) -> Result<FileHistory> {
    let mut got = log(runner, cwd, rev, &format!(":(literal){path}"), true).await?;
    if got.commits.is_empty() && path.contains('\u{FFFD}') {
        // A name git gave with bytes that are not UTF-8 reached the UI with U+FFFD for them:
        // a glob finds it, which `--follow` does not take (its history without its renames,
        // then). The glob may name other files: only the commits of the one whose name reads
        // the same are kept.
        got = log(runner, cwd, rev, &pathspec(path), false).await?;
        got.commits.retain(|c| c.path == path);
    }
    Ok(got)
}

/// `git log` of the files `spec` names, from `rev`, following renames with `follow`.
async fn log(
    runner: &GitRunner,
    cwd: &Path,
    rev: &str,
    spec: &str,
    follow: bool,
) -> Result<FileHistory> {
    // One more than is listed says whether there are more.
    let count = format!("--max-count={}", HISTORY_COMMITS + 1);
    let mut args = vec!["log"];
    if follow {
        args.push("--follow");
    }
    args.extend([
        "-M",
        "-z",
        "--name-status",
        // The first commit's files are listed whatever `log.showRoot` says.
        "--root",
        // A merge that resolved the file to something neither side had is listed (one that
        // only took a side's version is not: that side's commits are).
        "--diff-merges=dense-combined",
        "--no-show-signature",
        "--no-color",
        HISTORY_FORMAT,
        count.as_str(),
        rev,
        "--",
        spec,
    ]);
    let cap = Cap {
        bytes: 8 * 1024 * 1024,
        lines: usize::MAX,
    };
    let read = read_capped(runner, cwd, &args, cap).await?;
    if runner.is_stopped() {
        return Err(CoreError::new(ErrorCode::Io, STOPPED));
    }
    if !read.over && read.code != 0 {
        // Before the first commit there is no HEAD: no history yet.
        if is_unborn(&read.stderr) {
            return Ok(FileHistory {
                commits: Vec::new(),
                truncated: false,
            });
        }
        return Err(git_failed(&args, read.code, &read.stderr));
    }
    let mut commits = parse_history(&String::from_utf8_lossy(&read.out));
    if read.over {
        // The last one may be cut short.
        commits.pop();
    }
    let truncated = read.over || commits.len() > HISTORY_COMMITS;
    commits.truncate(HISTORY_COMMITS);
    Ok(FileHistory { commits, truncated })
}

/// git's words for a HEAD that names no commit yet.
fn is_unborn(stderr: &str) -> bool {
    stderr.contains("does not have any commits yet")
        || stderr.contains("bad default revision")
        || stderr.contains("unknown revision or path not in the working tree")
        || stderr.contains("bad revision 'HEAD'")
}

/// The commits of [`HISTORY_FORMAT`]'s output with `-z --name-status`, read in order: a
/// commit's fields up to the format's end (its last separator and a NUL), then its entry for
/// the file, NUL after each of its parts (a rename or copy: the letter and score, the old
/// name, the new one), so a name is taken whole whatever characters it has. A merge's entry
/// has two letters; one with no entry (a merge that only took a side's version) is left out.
fn parse_history(text: &str) -> Vec<FileCommit> {
    const END: &str = "\u{1f}\0";
    let mut commits = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(RECORD) {
        rest = &rest[start + RECORD.len_utf8()..];
        let Some(end) = rest.find(END) else { break };
        let header = &rest[..end];
        rest = &rest[end + END.len()..];
        let mut fields = header.splitn(5, FIELD);
        let (Some(hash), Some(parents), Some(author), Some(time), Some(subject)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        // Before the entry's letter: a newline, or (a merge's) a NUL.
        rest = rest.trim_start_matches(['\n', '\0']);
        if rest.is_empty() || rest.starts_with(RECORD) {
            continue;
        }
        let mut part = || {
            let (p, after) = rest.split_once('\0').unwrap_or((rest, ""));
            rest = after;
            p.to_owned()
        };
        let letters = part();
        // A merge's (combined) entry has a letter for each parent and names the file once.
        let combined = letters.len() > 1 && !letters.as_bytes()[1].is_ascii_digit();
        let status = if combined {
            EntryStatus::M
        } else {
            status_of(&letters)
        };
        let first = part();
        let (path, old_path) = if matches!(status, EntryStatus::R | EntryStatus::C) {
            (part(), Some(first))
        } else {
            (first, None)
        };
        if hash.is_empty() {
            continue;
        }
        commits.push(FileCommit {
            hash: hash.to_owned(),
            parents: parents.split_whitespace().map(str::to_owned).collect(),
            author: author.to_owned(),
            time: time.parse().unwrap_or(0),
            subject: subject.to_owned(),
            path,
            old_path,
            status,
        });
    }
    commits
}

fn status_of(letter: &str) -> EntryStatus {
    match letter.as_bytes().first() {
        Some(b'A') => EntryStatus::A,
        Some(b'D') => EntryStatus::D,
        Some(b'R') => EntryStatus::R,
        Some(b'C') => EntryStatus::C,
        Some(b'T') => EntryStatus::T,
        _ => EntryStatus::M,
    }
}

async fn blame(
    runner: &GitRunner,
    cwd: &Path,
    commit: Option<&str>,
    path: &str,
) -> Result<FileBlame> {
    let body = |body| FileBlame {
        path: path.to_owned(),
        body,
    };
    let mut args: Vec<String> = Vec::new();
    if commit.is_none() {
        // The file on the disk is read: no filter of the repository's runs for it.
        args = crate::ai::context::no_filters(runner, cwd).await?;
    }
    // No conversion program of the user's configuration runs on the file (as for a diff).
    args.extend(["blame", "--porcelain", "--no-progress", "--no-textconv"].map(str::to_owned));
    if let Some(commit) = commit {
        args.push(commit.to_owned());
    }
    args.extend(["--".to_owned(), path.to_owned()]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // The file's lines are counted as they are read (each comes with a header line or a
    // dozen, so git's lines say little of the file's).
    let cap = Cap {
        bytes: BLAME_BYTES,
        lines: usize::MAX,
    };
    let read = read_capped(runner, cwd, &args, cap).await?;
    if runner.is_stopped() {
        return Err(CoreError::new(ErrorCode::Io, STOPPED));
    }
    if read.over {
        return Ok(body(BlameBody::TooLarge));
    }
    if read.code != 0 {
        // Not in that commit (deleted there, or new and not committed yet). `git blame` takes
        // the path itself, not a pathspec: a name read lossily (U+FFFD for bytes that are not
        // UTF-8) is not found either.
        if read.stderr.contains("no such path") || read.stderr.contains("no such ref") {
            return Ok(body(BlameBody::Missing));
        }
        // A worktree's file that is deleted on the disk.
        if commit.is_none() && read.stderr.contains("Cannot lstat") {
            return Ok(body(BlameBody::Deleted));
        }
        return Err(git_failed(&args, read.code, &read.stderr));
    }
    Ok(body(parse_blame(&read.out)))
}

/// `git blame --porcelain`'s output: each line of the file under a header naming the commit
/// it is from, that commit's details given the first time it is named.
fn parse_blame(out: &[u8]) -> BlameBody {
    let mut commits: Vec<BlameCommit> = Vec::new();
    let mut index: HashMap<String, u32> = HashMap::new();
    let mut lines: Vec<String> = Vec::new();
    let mut owners: Vec<u32> = Vec::new();
    let mut current: Option<u32> = None;
    for raw in out.split(|b| *b == b'\n') {
        if let Some(content) = raw.strip_prefix(b"\t") {
            let Some(owner) = current else { continue };
            if content.contains(&0) {
                return BlameBody::Binary;
            }
            if lines.len() == BLAME_LINES {
                return BlameBody::TooLarge;
            }
            let content = content.strip_suffix(b"\r").unwrap_or(content);
            lines.push(String::from_utf8_lossy(content).into_owned());
            owners.push(owner);
            continue;
        }
        let line = String::from_utf8_lossy(raw);
        let (word, rest) = line.split_once(' ').unwrap_or((line.as_ref(), ""));
        if is_object_name(word) {
            let at = *index.entry(word.to_owned()).or_insert_with(|| {
                commits.push(BlameCommit {
                    hash: word.to_owned(),
                    uncommitted: word.bytes().all(|b| b == b'0'),
                    author: String::new(),
                    time: 0,
                    subject: String::new(),
                });
                u32::try_from(commits.len() - 1).unwrap_or(u32::MAX)
            });
            current = Some(at);
            continue;
        }
        let Some(commit) = current.and_then(|i| commits.get_mut(i as usize)) else {
            continue;
        };
        match word {
            "author" => rest.clone_into(&mut commit.author),
            "author-time" => commit.time = rest.parse().unwrap_or(0),
            "summary" => rest.clone_into(&mut commit.subject),
            _ => {}
        }
    }
    for commit in &mut commits {
        if commit.uncommitted {
            // git's stand-ins ("Not Committed Yet", "Version of a from a") are not shown.
            commit.author.clear();
            commit.subject.clear();
        }
    }
    BlameBody::Lines {
        commits,
        lines,
        owners,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "add1055136104d8e63cfd6e47c8f06924d037965";
    const B: &str = "69844bc48de5263600ab412b9b9e158075fbadf1";

    #[test]
    fn a_history_is_read_with_each_commits_name_for_the_file() {
        let text = format!(
            "\u{1e}{A}\u{1f}{B}\u{1f}Ada\u{1f}1796661696\u{1f}Add four\u{1f}\0\nM\0b.txt\0\
             \u{1e}{B}\u{1f}\u{1f}Ada Lovelace\u{1f}1796661600\u{1f}Rename it\u{1f}\0\nR087\0a.txt\0b.txt\0"
        );
        let commits = parse_history(&text);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].hash, A);
        assert_eq!(commits[0].parents, vec![B.to_owned()]);
        assert_eq!(commits[0].subject, "Add four");
        assert_eq!(commits[0].status, EntryStatus::M);
        assert_eq!(commits[0].path, "b.txt");
        assert_eq!(commits[0].old_path, None);
        assert_eq!(commits[1].author, "Ada Lovelace");
        assert_eq!(commits[1].time, 1_796_661_600);
        assert!(commits[1].parents.is_empty());
        assert_eq!(commits[1].status, EntryStatus::R);
        assert_eq!(commits[1].path, "b.txt");
        assert_eq!(commits[1].old_path.as_deref(), Some("a.txt"));
    }

    #[test]
    fn a_subject_with_the_separators_git_cannot_write_is_kept_whole() {
        // Tabs, quotes and newline-looking text are a subject's own.
        let text =
            format!("\u{1e}{A}\u{1f}\u{1f}Ada\u{1f}1\u{1f}Say \"hi\"\tthere\u{1f}\0\nA\0a b.txt\0");
        let commits = parse_history(&text);
        assert_eq!(commits[0].subject, "Say \"hi\"\tthere");
        assert_eq!(commits[0].status, EntryStatus::A);
        assert_eq!(commits[0].path, "a b.txt");
    }

    #[test]
    fn a_merges_entry_names_the_file_once_and_one_without_an_entry_is_left_out() {
        let text = format!(
            "\u{1e}{A}\u{1f}{B} {B}\u{1f}Ada\u{1f}1\u{1f}Took a side\u{1f}\0\0\
             \u{1e}{B}\u{1f}{A} {A}\u{1f}Ada\u{1f}1\u{1f}Resolved\u{1f}\0\0MM\0b\u{1e}.txt\0\
             \u{1e}{A}\u{1f}\u{1f}Ada\u{1f}1\u{1f}Add\u{1f}\0\nA\0a.txt\0"
        );
        let commits = parse_history(&text);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].subject, "Resolved");
        assert_eq!(commits[0].status, EntryStatus::M);
        assert_eq!(commits[0].path, "b\u{1e}.txt");
        assert_eq!(commits[0].old_path, None);
        assert_eq!(commits[1].path, "a.txt");
    }

    #[test]
    fn a_blame_gives_each_line_its_commit_and_each_commit_once() {
        let out = format!(
            "{zero} 1 1 1\nauthor Not Committed Yet\nauthor-mail <not.committed.yet>\n\
             author-time 1796661697\nauthor-tz +0000\nsummary Version of b.txt from b.txt\n\
             previous {A} b.txt\nfilename b.txt\n\tzero\n\
             {B} 1 2 2\nauthor Ada\nauthor-mail <ada@example.com>\nauthor-time 1796661696\n\
             author-tz +0000\nsummary Rename and change\nfilename b.txt\n\tone\n\
             {B} 2 3\n\ttwo changed\r\n\
             {A} 4 4 1\nauthor Grace\nauthor-time 1796661700\nsummary Add four\n\
             previous {B} b.txt\nfilename b.txt\n\tfour\n",
            zero = "0".repeat(40)
        );
        let BlameBody::Lines {
            commits,
            lines,
            owners,
        } = parse_blame(out.as_bytes())
        else {
            panic!("lines expected");
        };
        assert_eq!(lines, vec!["zero", "one", "two changed", "four"]);
        assert_eq!(owners, vec![0, 1, 1, 2]);
        assert_eq!(commits.len(), 3);
        assert!(commits[0].uncommitted);
        assert_eq!(commits[0].author, "");
        assert_eq!(commits[0].subject, "");
        assert_eq!(commits[1].hash, B);
        assert_eq!(commits[1].author, "Ada");
        assert_eq!(commits[1].time, 1_796_661_696);
        assert_eq!(commits[1].subject, "Rename and change");
        assert!(!commits[1].uncommitted);
        assert_eq!(commits[2].author, "Grace");
    }

    #[test]
    fn a_line_that_looks_like_a_header_is_still_the_files_line() {
        // The file's own lines come after a tab, whatever they say.
        let out = format!("{A} 1 1 1\nauthor Ada\nsummary One\nfilename a\n\t{B} 1 1 1\n");
        let BlameBody::Lines { commits, lines, .. } = parse_blame(out.as_bytes()) else {
            panic!("lines expected");
        };
        assert_eq!(commits.len(), 1);
        assert_eq!(lines, vec![format!("{B} 1 1 1")]);
    }

    #[test]
    fn a_binary_file_is_said_to_be_one() {
        let out = format!("{A} 1 1 1\nauthor Ada\nsummary One\nfilename a\n\tPNG\0\x01\n");
        assert_eq!(parse_blame(out.as_bytes()), BlameBody::Binary);
    }

    #[test]
    fn an_empty_file_has_no_lines() {
        assert_eq!(
            parse_blame(b""),
            BlameBody::Lines {
                commits: Vec::new(),
                lines: Vec::new(),
                owners: Vec::new()
            }
        );
    }
}
