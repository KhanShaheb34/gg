//! The diff view's syntax colours, on real throwaway repositories: a worktree's file (its old
//! side HEAD's blob, its new side the file on the disk), a commit's file (both blobs), an
//! untracked file; the colours wait under the diff's ticket and land on the right lines; a
//! second look at the same file reads no blob again; a link is never read; nothing is
//! written into the repository; a newer request for the view takes the older one's place.

mod common;

use std::path::Path;

use common::{TIMEOUT, harness};
use gg_core::dto::{DiffBody, DiffLineKind, DiffSource, FileDiff};
use gg_core::repo::RepoManager;
use gg_core::syntax::worker;
use gg_core::testutil::TestRepo;

fn worktree(path: &Path) -> DiffSource {
    DiffSource::Worktree {
        worktree: path.to_path_buf(),
        untracked: false,
    }
}

async fn diff_of(
    m: &RepoManager,
    id: u32,
    view: &str,
    source: &DiffSource,
    path: &str,
) -> FileDiff {
    tokio::time::timeout(
        TIMEOUT,
        m.file_diff(id, view, source, path, None, false, true),
    )
    .await
    .expect("answers")
    .unwrap()
}

/// The diff's lines with their colours: (marker and text, the class letters of its pieces).
async fn coloured(d: &FileDiff) -> Vec<(String, String)> {
    let ticket = d.syntax.expect("a ticket");
    let (colours, done) = tokio::time::timeout(TIMEOUT, worker::colours(ticket, false))
        .await
        .expect("answers")
        .expect("colours");
    assert!(done);
    let colours = colours.to_vec();
    let DiffBody::Text { hunks, .. } = &d.body else {
        panic!("{:?}", d.body)
    };
    let lines: Vec<_> = hunks.iter().flat_map(|h| &h.lines).collect();
    assert_eq!(lines.len(), colours.len());
    lines
        .iter()
        .zip(colours)
        .map(|(l, c)| {
            let mark = match l.kind {
                DiffLineKind::Add => '+',
                DiffLineKind::Del => '-',
                DiffLineKind::Context => ' ',
                DiffLineKind::Note => '\\',
            };
            let classes: String = c.chars().filter(char::is_ascii_alphabetic).collect();
            (format!("{mark}{}", l.text), classes)
        })
        .collect()
}

fn class_of<'a>(lines: &'a [(String, String)], text: &str) -> &'a str {
    &lines
        .iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("no line {text:?} in {lines:?}"))
        .1
}

fn listing(dir: &Path) -> Vec<(std::path::PathBuf, u64, std::time::SystemTime)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let meta = std::fs::symlink_metadata(e.path()).unwrap();
            if meta.is_dir() {
                stack.push(e.path());
            } else {
                out.push((e.path(), meta.len(), meta.modified().unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// A worktree's file: the old side from HEAD's blob, the new from the disk; a comment opened
/// far above a hunk colours the hunk's lines; nothing is written into the repository; the
/// same file again reads no blob (its colours are kept).
#[tokio::test]
async fn a_worktree_files_colours_come_from_head_and_the_disk() {
    let repo = TestRepo::new();
    let mut base: Vec<String> = (0..40).map(|i| format!("let v{i} = {i};")).collect();
    base.insert(0, "/*".into());
    base.insert(30, "*/".into());
    repo.write("src/a.ts", base.join("\n") + "\n");
    repo.commit_all("base");
    let mut now = base.clone();
    now[25] = "let changed = \"inside the comment\";".into();
    now[35] = "let after = \"code\";".into();
    repo.write("src/a.ts", now.join("\n") + "\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let git_dir = repo.path().join(".git");
    let before = listing(&git_dir);
    let d = diff_of(&h.m, id, "worktree", &worktree(repo.path()), "src/a.ts").await;
    let lines = coloured(&d).await;
    // Inside the comment that opened at the top: all comment, both sides.
    assert_eq!(
        class_of(&lines, "+let changed = \"inside the comment\";"),
        "b"
    );
    assert_eq!(class_of(&lines, &format!("-{}", base[25])), "b");
    // Past its end: code, a keyword and a string.
    let after = class_of(&lines, "+let after = \"code\";");
    assert!(after.starts_with('d') && after.contains('c'), "{after}");
    let removed = class_of(&lines, &format!("-{}", base[35]));
    assert!(removed.contains('d') && removed.contains('e'), "{removed}");
    assert_eq!(listing(&git_dir), before, "nothing in .git changed");

    // Again: the HEAD side comes from the kept colours, not from git.
    let reads = |h: &common::Harness| {
        h.log
            .since(0)
            .iter()
            .filter(|r| {
                r.args.iter().any(|a| a == "cat-file") && r.args.iter().any(|a| a == "blob")
            })
            .count()
    };
    let first = reads(&h);
    assert_eq!(first, 1, "HEAD's blob read once");
    let d = diff_of(&h.m, id, "worktree", &worktree(repo.path()), "src/a.ts").await;
    assert_eq!(coloured(&d).await, lines);
    assert_eq!(reads(&h), first, "no blob read again");
}

/// A commit's file: both sides from their blobs, the old side's removed line coloured too.
#[tokio::test]
async fn a_commits_files_colours_come_from_its_blobs() {
    let repo = TestRepo::new();
    repo.write("main.py", "# tool\ndef total(items):\n    return 1\n");
    let from = repo.commit_all("base");
    repo.write("main.py", "# tool\ndef total(items):\n    return \"two\"\n");
    let to = repo.commit_all("change");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let source = DiffSource::Commits {
        from: Some(from.trim().to_owned()),
        to: to.trim().to_owned(),
    };
    let d = diff_of(&h.m, id, "commit", &source, "main.py").await;
    let lines = coloured(&d).await;
    assert_eq!(class_of(&lines, " # tool"), "b");
    assert!(class_of(&lines, " def total(items):").starts_with('d'));
    assert!(class_of(&lines, "-    return 1").contains('e'));
    assert!(class_of(&lines, "+    return \"two\"").contains('c'));
}

/// An untracked file: its content as read for its diff; a script without an extension by its
/// first line; a file of no known language and a link have no ticket or plain colours.
#[tokio::test]
async fn untracked_files_and_scripts_by_their_first_line() {
    let repo = TestRepo::new();
    repo.write("a.txt", "a\n");
    repo.commit_all("base");
    repo.write("tool", "#!/bin/sh\n# say hi\necho \"hi\"\n");
    repo.write("notes", "just words\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let source = DiffSource::Worktree {
        worktree: repo.path().to_path_buf(),
        untracked: true,
    };
    let d = diff_of(&h.m, id, "untracked", &source, "tool").await;
    let lines = coloured(&d).await;
    assert_eq!(class_of(&lines, "+# say hi"), "b");
    assert!(class_of(&lines, "+echo \"hi\"").contains('c'));
    let d = diff_of(&h.m, id, "untracked", &source, "notes").await;
    let ticket = d
        .syntax
        .expect("a ticket: its first line is read in the background");
    assert!(
        worker::colours(ticket, false).await.is_none(),
        "no language: plain"
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("a.txt", repo.path().join("link.rs")).unwrap();
        let d = diff_of(&h.m, id, "untracked", &source, "link.rs").await;
        assert_eq!(d.syntax, None, "a link is never read");
    }
}

/// A newer request for the view takes the older one's place: the older ticket answers
/// nothing; another view keeps its own.
#[tokio::test]
async fn a_newer_request_for_the_view_takes_the_older_ones_place() {
    let repo = TestRepo::new();
    repo.write("a.rs", "fn a() {}\n");
    repo.write("b.rs", "fn b() {}\n");
    repo.commit_all("base");
    repo.write("a.rs", "fn a() { 1 }\n");
    repo.write("b.rs", "fn b() { 2 }\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let wt = worktree(repo.path());
    let older = diff_of(&h.m, id, "one", &wt, "a.rs").await;
    let other = diff_of(&h.m, id, "two", &wt, "a.rs").await;
    let newer = diff_of(&h.m, id, "one", &wt, "b.rs").await;
    assert!(
        worker::colours(older.syntax.unwrap(), false)
            .await
            .is_none()
    );
    assert!(!coloured(&newer).await.is_empty());
    assert!(!coloured(&other).await.is_empty());
}

#[tokio::test]
async fn a_closed_repositorys_colours_are_dropped() {
    let repo = TestRepo::new();
    repo.write("a.rs", "fn a() {}\n");
    repo.commit_all("base");
    repo.write("a.rs", "fn a() { 1 }\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let wt = worktree(repo.path());
    // Its view and the one colouring ahead, neither asked for since.
    let shown = diff_of(&h.m, id, "diff-1", &wt, "a.rs").await;
    let ahead = diff_of(&h.m, id, "diff-1-ahead", &wt, "a.rs").await;
    h.m.close(id).await.unwrap();
    for d in [shown, ahead] {
        assert!(worker::colours(d.syntax.unwrap(), false).await.is_none());
    }
}
