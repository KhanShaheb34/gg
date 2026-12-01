//! `file_diff`: one file's diff for the diff view, on real throwaway repositories. A worktree's
//! file against HEAD (modified, new, untracked, deleted, renamed, mode, binary, conflicted,
//! too large, an empty repository, a linked worktree), a commit's against its first parent or
//! the empty tree, a range; odd and unreadable names; what is refused; nothing of the
//! repository's configuration runs (external diff, text conversion, a filter) and nothing is
//! written into the repository; a newer request for the view takes the older one's place.

mod common;

use std::path::Path;
use std::time::Duration;

use common::{TIMEOUT, harness};
use gg_core::dto::{DiffBody, DiffLineKind, DiffSource, EntryStatus, FileDiff};
use gg_core::error::{CoreError, ErrorCode};
use gg_core::git::diff::{DIFF_LINES, DIFF_LINES_MAX};
use gg_core::repo::RepoManager;
use gg_core::testutil::TestRepo;

fn worktree(path: &Path) -> DiffSource {
    DiffSource::Worktree {
        worktree: path.to_path_buf(),
        untracked: false,
    }
}

fn untracked(path: &Path) -> DiffSource {
    DiffSource::Worktree {
        worktree: path.to_path_buf(),
        untracked: true,
    }
}

fn commits(from: Option<&str>, to: &str) -> DiffSource {
    DiffSource::Commits {
        from: from.map(str::to_owned),
        to: to.to_owned(),
    }
}

async fn diff_of(
    m: &RepoManager,
    id: u32,
    source: &DiffSource,
    path: &str,
    old: Option<&str>,
    anyway: bool,
) -> Result<FileDiff, CoreError> {
    tokio::time::timeout(
        TIMEOUT,
        m.file_diff(id, "view", source, path, old, anyway, false),
    )
    .await
    .expect("answers")
}

/// The lines of a text diff as git shows them: `+x`, `-y`, ` z`, `\ note`.
fn lines(d: &FileDiff) -> Vec<String> {
    let DiffBody::Text { hunks, .. } = &d.body else {
        panic!("not text: {:?}", d.body);
    };
    hunks
        .iter()
        .flat_map(|h| &h.lines)
        .map(|l| {
            let mark = match l.kind {
                DiffLineKind::Add => '+',
                DiffLineKind::Del => '-',
                DiffLineKind::Context => ' ',
                DiffLineKind::Note => '\\',
            };
            format!("{mark}{}", l.text)
        })
        .collect()
}

#[tokio::test]
async fn a_modified_file_is_its_hunks_against_head() {
    let repo = TestRepo::new();
    let text: String = (1..=30).map(|i| format!("line {i}\n")).collect();
    repo.write("src/a.txt", &text);
    repo.commit_all("base");
    repo.write(
        "src/a.txt",
        text.replace("line 3\n", "line three\n")
            .replace("line 25\n", "line 25\nline 25.5\n"),
    );
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let d = diff_of(
        &h.m,
        snap.repo_id,
        &worktree(repo.path()),
        "src/a.txt",
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(d.status, EntryStatus::M);
    assert_eq!((d.additions, d.deletions), (2, 1));
    assert!(!d.conflicted);
    let DiffBody::Text { hunks, truncated } = &d.body else {
        panic!("{:?}", d.body)
    };
    assert!(!truncated);
    assert_eq!(hunks.len(), 2);
    let changed: Vec<_> = hunks[0]
        .lines
        .iter()
        .filter(|l| l.kind != DiffLineKind::Context)
        .map(|l| (l.kind, l.old, l.new, l.text.as_str()))
        .collect();
    assert_eq!(
        changed,
        [
            (DiffLineKind::Del, Some(3), None, "line 3"),
            (DiffLineKind::Add, None, Some(3), "line three"),
        ]
    );
    assert_eq!(
        hunks[1]
            .lines
            .iter()
            .find(|l| l.kind == DiffLineKind::Add)
            .map(|l| l.new),
        Some(Some(26))
    );
}

#[tokio::test]
async fn new_deleted_renamed_mode_binary_and_unchanged() {
    let repo = TestRepo::new();
    repo.write("gone.txt", "one\ntwo\n");
    repo.write("old name.txt", "same\ncontent\n");
    repo.write("tool.sh", "echo hi\n");
    repo.write("logo.bin", b"\x89PNG\0\0\x01");
    repo.write("kept.txt", "kept\n");
    repo.commit_all("base");
    std::fs::remove_file(repo.path().join("gone.txt")).unwrap();
    repo.git(&["mv", "old name.txt", "new name.txt"]);
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "staged.txt"]);
    repo.write("logo.bin", b"\x89PNG\0\0\x02");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let f = repo.path().join("tool.sh");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let wt = worktree(repo.path());

    let gone = diff_of(&h.m, id, &wt, "gone.txt", None, false)
        .await
        .unwrap();
    assert_eq!(gone.status, EntryStatus::D);
    assert_eq!(lines(&gone), ["-one", "-two"]);

    let renamed = diff_of(&h.m, id, &wt, "new name.txt", Some("old name.txt"), false)
        .await
        .unwrap();
    assert_eq!(renamed.status, EntryStatus::R);
    assert_eq!(renamed.old_path.as_deref(), Some("old name.txt"));
    assert_eq!(renamed.similarity, Some(100));
    assert_eq!(renamed.body, DiffBody::NoText);

    let staged = diff_of(&h.m, id, &wt, "staged.txt", None, false)
        .await
        .unwrap();
    assert_eq!(staged.status, EntryStatus::A);
    assert_eq!(lines(&staged), ["+staged"]);

    let bin = diff_of(&h.m, id, &wt, "logo.bin", None, false)
        .await
        .unwrap();
    assert_eq!(bin.body, DiffBody::Binary);

    #[cfg(unix)]
    {
        let mode = diff_of(&h.m, id, &wt, "tool.sh", None, false)
            .await
            .unwrap();
        assert_eq!(mode.body, DiffBody::NoText);
        assert_eq!(
            (mode.old_mode.as_deref(), mode.new_mode.as_deref()),
            (Some("100644"), Some("100755"))
        );
    }

    // Nothing changed (committed or put back while it showed).
    let same = diff_of(&h.m, id, &wt, "kept.txt", None, false)
        .await
        .unwrap();
    assert_eq!(same.body, DiffBody::Unchanged);
}

/// A file made a link is one change of kind (`T`): its old lines and the link's target, both
/// shown, in the worktree and in a commit.
#[cfg(unix)]
#[tokio::test]
async fn a_file_made_a_link_shows_both_sides() {
    let repo = TestRepo::new();
    repo.write("f", "one\ntwo\n");
    let base = repo.commit_all("base");
    std::fs::remove_file(repo.path().join("f")).unwrap();
    std::os::unix::fs::symlink("target/path", repo.path().join("f")).unwrap();
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let want = [
        "-one",
        "-two",
        "+target/path",
        "\\No newline at end of file",
    ];
    let d = diff_of(&h.m, id, &worktree(repo.path()), "f", None, false)
        .await
        .unwrap();
    assert_eq!(d.status, EntryStatus::T);
    assert_eq!(
        (d.old_mode.as_deref(), d.new_mode.as_deref()),
        (Some("100644"), Some("120000"))
    );
    assert_eq!(lines(&d), want);
    assert_eq!((d.additions, d.deletions), (1, 2));
    let head = repo.commit_all("a link now");
    let d = diff_of(&h.m, id, &commits(Some(&base), &head), "f", None, false)
        .await
        .unwrap();
    assert_eq!(d.status, EntryStatus::T);
    assert_eq!(lines(&d), want);
}

/// A submodule made a file, and a file made a submodule: the file's lines and the submodule's
/// commit, both shown (not only the submodule's two commits).
#[tokio::test]
async fn a_submodule_made_a_file_and_back_shows_the_files_lines() {
    let repo = TestRepo::new();
    let sub = "1234567890123456789012345678901234567890";
    repo.commit("base");
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{sub},thing"),
    ]);
    repo.git(&["commit", "-q", "-m", "a submodule"]);
    let with_sub = repo.git(&["rev-parse", "HEAD"]).trim().to_owned();
    repo.git(&["rm", "-q", "--cached", "thing"]);
    repo.write("thing", "now a file\n");
    repo.git(&["add", "thing"]);
    repo.git(&["commit", "-q", "-m", "a file"]);
    let with_file = repo.git(&["rev-parse", "HEAD"]).trim().to_owned();
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let d = diff_of(
        &h.m,
        id,
        &commits(Some(&with_sub), &with_file),
        "thing",
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(d.status, EntryStatus::T);
    let l = lines(&d);
    assert!(l.contains(&format!("-Subproject commit {sub}")), "{l:?}");
    assert!(l.contains(&"+now a file".to_owned()), "{l:?}");
    let back = diff_of(
        &h.m,
        id,
        &commits(Some(&with_file), &with_sub),
        "thing",
        None,
        false,
    )
    .await
    .unwrap();
    let l = lines(&back);
    assert!(l.contains(&"-now a file".to_owned()), "{l:?}");
    assert!(l.contains(&format!("+Subproject commit {sub}")), "{l:?}");
}

/// A rename staged and then changed past git's likeness: git says the old name was deleted
/// and the new one made, the old one first; the new name's is the one shown.
#[tokio::test]
async fn a_rename_changed_past_recognition_shows_the_new_name() {
    let repo = TestRepo::new();
    repo.write("a.txt", "1\n2\n3\n4\n5\n6\n7\n8\n");
    repo.commit_all("base");
    repo.git(&["mv", "a.txt", "z.txt"]);
    repo.write("z.txt", "q\nw\ne\nr\nt\ny\nu\ni\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let d = diff_of(
        &h.m,
        id,
        &worktree(repo.path()),
        "z.txt",
        Some("a.txt"),
        false,
    )
    .await
    .unwrap();
    assert_eq!(d.path, "z.txt");
    assert_eq!(lines(&d)[0], "+q");
}

#[tokio::test]
async fn an_untracked_file_is_read_from_the_disk_every_line_added() {
    let repo = TestRepo::new();
    repo.commit("base");
    repo.write("todo.md", "- one\r\n- two\n- three");
    repo.write("empty.txt", "");
    repo.write("blob.dat", b"a\0b");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let src = untracked(repo.path());

    let d = diff_of(&h.m, id, &src, "todo.md", None, false)
        .await
        .unwrap();
    assert_eq!(d.status, EntryStatus::Untracked);
    assert_eq!(
        lines(&d),
        [
            "+- one",
            "+- two",
            "+- three",
            "\\No newline at end of file"
        ]
    );
    let DiffBody::Text { hunks, .. } = &d.body else {
        unreachable!()
    };
    assert!(hunks[0].lines[0].cr, "CR LF is kept apart");
    assert_eq!(d.additions, 3);

    assert_eq!(
        diff_of(&h.m, id, &src, "empty.txt", None, false)
            .await
            .unwrap()
            .body,
        DiffBody::NoText
    );
    assert_eq!(
        diff_of(&h.m, id, &src, "blob.dat", None, false)
            .await
            .unwrap()
            .body,
        DiffBody::Binary
    );
    // Gone meanwhile: said so, no error.
    assert_eq!(
        diff_of(&h.m, id, &src, "nothere.txt", None, false)
            .await
            .unwrap()
            .body,
        DiffBody::Missing
    );
}

#[cfg(unix)]
#[tokio::test]
async fn an_untracked_link_is_its_target_and_one_out_of_the_worktree_is_refused() {
    let repo = TestRepo::new();
    repo.commit("base");
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), "secret\n").unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret.txt"), repo.path().join("link"))
        .unwrap();
    std::os::unix::fs::symlink(outside.path(), repo.path().join("out")).unwrap();
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let src = untracked(repo.path());
    let link = diff_of(&h.m, id, &src, "link", None, false).await.unwrap();
    assert_eq!(link.new_mode.as_deref(), Some("120000"));
    let target = outside.path().join("secret.txt");
    assert_eq!(lines(&link)[0], format!("+{}", target.display()));
    // Through a folder that is a link out of the worktree: never read.
    let err = diff_of(&h.m, id, &src, "out/secret.txt", None, false)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadRequest);
}

/// No folder on the way is followed when it is a link, deeper down or pointing inside the
/// worktree too (git never lists a file under one); a link to a file inside is its target's
/// text, not the file; a pipe is not waited on.
#[cfg(unix)]
#[tokio::test]
async fn no_link_on_the_way_to_an_untracked_file_is_followed() {
    let repo = TestRepo::new();
    repo.commit("base");
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), "secret\n").unwrap();
    repo.write("a/real/inner.txt", "inner\n");
    std::os::unix::fs::symlink(outside.path(), repo.path().join("a/out")).unwrap();
    std::os::unix::fs::symlink(repo.path().join("a/real"), repo.path().join("a/alias")).unwrap();
    std::os::unix::fs::symlink("real/inner.txt", repo.path().join("a/to-inner")).unwrap();
    let fifo = repo.path().join("pipe");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let src = untracked(repo.path());
    for through in ["a/out/secret.txt", "a/alias/inner.txt"] {
        let err = diff_of(&h.m, id, &src, through, None, false)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::BadRequest, "{through}");
    }
    let link = diff_of(&h.m, id, &src, "a/to-inner", None, false)
        .await
        .unwrap();
    assert_eq!(lines(&link)[0], "+real/inner.txt");
    // Under a real folder: read.
    let inner = diff_of(&h.m, id, &src, "a/real/inner.txt", None, false)
        .await
        .unwrap();
    assert_eq!(lines(&inner), ["+inner"]);
    let pipe = diff_of(&h.m, id, &src, "pipe", None, false).await.unwrap();
    assert_eq!(pipe.body, DiffBody::NoText);
}

/// Windows: a junction on the way out of the worktree is refused; one at the path is not
/// followed. (Symbolic links need a privilege CI does not have; a junction is the reparse
/// point anyone can make.)
#[cfg(windows)]
#[tokio::test]
async fn a_junction_to_an_untracked_file_is_never_followed() {
    let repo = TestRepo::new();
    repo.commit("base");
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), "secret\n").unwrap();
    let junction = |name: &str| {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(repo.path().join(name))
            .arg(outside.path())
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    };
    junction("out");
    repo.write("real/inner.txt", "inner\n");
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(repo.path().join("alias"))
        .arg(repo.path().join("real"))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let src = untracked(repo.path());
    let err = diff_of(&h.m, id, &src, "out/secret.txt", None, false)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadRequest);
    let at = diff_of(&h.m, id, &src, "out", None, false).await.unwrap();
    assert_eq!(at.new_mode.as_deref(), Some("120000"), "{at:?}");
    let DiffBody::Text { hunks, .. } = &at.body else {
        panic!("{:?}", at.body)
    };
    assert!(hunks[0].lines.iter().all(|l| !l.text.contains("secret")));
    // A junction on the way that stays inside the worktree is not followed either (as a link
    // folder on Unix); the folder itself is read.
    let err = diff_of(&h.m, id, &src, "alias/inner.txt", None, false)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadRequest);
    let inner = diff_of(&h.m, id, &src, "real/inner.txt", None, false)
        .await
        .unwrap();
    assert_eq!(lines(&inner), ["+inner"]);
}

#[tokio::test]
async fn a_conflicted_file_is_the_working_trees_copy_with_its_markers() {
    let repo = TestRepo::new();
    repo.write("a.txt", "one\ntwo\n");
    repo.commit_all("base");
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("a.txt", "one\nSIDE\n");
    repo.commit_all("side");
    repo.checkout("main");
    repo.write("a.txt", "one\nMAIN\n");
    repo.commit_all("main");
    assert!(!repo.git_succeeds(&["merge", "-q", "side"]));
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let d = diff_of(&h.m, id, &worktree(repo.path()), "a.txt", None, false)
        .await
        .unwrap();
    assert!(d.conflicted);
    let got = lines(&d);
    assert!(got.contains(&"+<<<<<<< HEAD".to_owned()), "{got:?}");
    assert!(got.contains(&"+>>>>>>> side".to_owned()), "{got:?}");
}

#[tokio::test]
async fn past_the_cap_a_file_is_too_large_unless_shown_anyway() {
    let repo = TestRepo::new();
    repo.write("big.txt", "x\n");
    repo.commit_all("base");
    let n = DIFF_LINES + 10;
    let text: String = (0..n).map(|i| format!("{i}\n")).collect();
    repo.write("big.txt", &text);
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let wt = worktree(repo.path());
    let d = diff_of(&h.m, id, &wt, "big.txt", None, false)
        .await
        .unwrap();
    assert_eq!(
        d.body,
        DiffBody::TooLarge {
            size: Some(text.len() as u64),
            can_show: true
        }
    );
    assert_eq!(d.status, EntryStatus::M, "its header is still read");
    let shown = diff_of(&h.m, id, &wt, "big.txt", None, true).await.unwrap();
    let DiffBody::Text { truncated, .. } = &shown.body else {
        panic!()
    };
    assert!(!truncated);
    assert_eq!(shown.additions as usize, n);

    // An untracked file past the most even Show anyway reads: its first part, said to be cut.
    let huge: String = (0..DIFF_LINES_MAX + 5).map(|_| "y\n").collect();
    repo.write("huge.txt", &huge);
    let src = untracked(repo.path());
    let d = diff_of(&h.m, id, &src, "huge.txt", None, false)
        .await
        .unwrap();
    assert!(matches!(d.body, DiffBody::TooLarge { .. }));
    let d = diff_of(&h.m, id, &src, "huge.txt", None, true)
        .await
        .unwrap();
    let DiffBody::Text { truncated, .. } = &d.body else {
        panic!()
    };
    assert!(truncated);
    assert_eq!(d.additions as usize, DIFF_LINES_MAX);
}

#[tokio::test]
async fn an_empty_repository_compares_with_nothing() {
    let repo = TestRepo::new();
    repo.write("first.txt", "hello\n");
    repo.git(&["add", "first.txt"]);
    repo.write("loose.txt", "loose\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let d = diff_of(&h.m, id, &worktree(repo.path()), "first.txt", None, false)
        .await
        .unwrap();
    assert_eq!(d.status, EntryStatus::A);
    assert_eq!(lines(&d), ["+hello"]);
    let d = diff_of(&h.m, id, &untracked(repo.path()), "loose.txt", None, false)
        .await
        .unwrap();
    assert_eq!(lines(&d), ["+loose"]);
}

#[tokio::test]
async fn a_linked_worktrees_file() {
    let repo = TestRepo::new();
    repo.write("a.txt", "a\n");
    repo.commit_all("base");
    let wt = repo.add_worktree("topic");
    std::fs::write(wt.join("a.txt"), "a\nb\n").unwrap();
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let d = diff_of(&h.m, id, &worktree(&wt), "a.txt", None, false)
        .await
        .unwrap();
    assert_eq!(lines(&d), [" a", "+b"]);
    // The main worktree's copy has no change.
    let d = diff_of(&h.m, id, &worktree(repo.path()), "a.txt", None, false)
        .await
        .unwrap();
    assert_eq!(d.body, DiffBody::Unchanged);
}

#[tokio::test]
async fn a_commits_file_against_its_first_parent_a_root_against_nothing_and_a_range() {
    let repo = TestRepo::new();
    repo.write("a.txt", "one\n");
    let root = repo.commit_all("root");
    repo.write("a.txt", "one\ntwo\n");
    let second = repo.commit_all("second");
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("side.txt", "side\n");
    repo.commit_all("side");
    repo.checkout("main");
    repo.write("a.txt", "one\ntwo\nthree\n");
    let third = repo.commit_all("third");
    let merge = repo.merge("side");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let d = diff_of(&h.m, id, &commits(None, &root), "a.txt", None, false)
        .await
        .unwrap();
    assert_eq!(d.status, EntryStatus::A);
    assert_eq!(lines(&d), ["+one"]);

    let d = diff_of(
        &h.m,
        id,
        &commits(Some(&root), &second),
        "a.txt",
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(lines(&d), [" one", "+two"]);

    // A merge against its first parent: only what the merge brought in.
    let d = diff_of(
        &h.m,
        id,
        &commits(Some(&third), &merge),
        "side.txt",
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(lines(&d), ["+side"]);
    let d = diff_of(
        &h.m,
        id,
        &commits(Some(&third), &merge),
        "a.txt",
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(d.body, DiffBody::Unchanged);

    // A range, as Committed on branch asks.
    let d = diff_of(
        &h.m,
        id,
        &commits(Some(&root), &third),
        "a.txt",
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(lines(&d), [" one", "+two", "+three"]);
}

#[tokio::test]
async fn a_submodules_move_is_its_two_commits() {
    let sub = TestRepo::new();
    let first = sub.commit("one");
    let second = sub.commit("two");
    let repo = TestRepo::new();
    repo.commit("base");
    repo.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        sub.path().to_str().unwrap(),
        "lib",
    ]);
    repo.git(&["-C", "lib", "checkout", "-q", &first]);
    let added = repo.commit_all("add lib");
    repo.git(&["-C", "lib", "checkout", "-q", &second]);
    let moved = repo.commit_all("move lib");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let d = diff_of(&h.m, id, &commits(Some(&added), &moved), "lib", None, false)
        .await
        .unwrap();
    assert_eq!(
        d.body,
        DiffBody::Submodule {
            old: Some(first),
            new: Some(second)
        }
    );
}

#[tokio::test]
async fn odd_names_are_read_as_they_are() {
    let repo = TestRepo::new();
    // Windows refuses `"`, `*` and `:` in a file's name; those are tried elsewhere only.
    let everywhere = [
        "a file with spaces.txt",
        "-rf",
        "--cached",
        "café/naïve.txt",
    ];
    let not_windows = ["quote\"d 'name'.txt", "star*.txt", ":(glob)magic"];
    let names: Vec<&str> = everywhere
        .into_iter()
        .chain(not_windows.into_iter().filter(|_| cfg!(not(windows))))
        .collect();
    let names = names.as_slice();
    for n in names {
        repo.write(n, "before\n");
    }
    #[cfg(unix)]
    repo.write("new\nline.txt", "before\n");
    repo.commit_all("base");
    for n in names {
        repo.write(n, "after\n");
    }
    #[cfg(unix)]
    repo.write("new\nline.txt", "after\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let wt = worktree(repo.path());
    let all = names
        .iter()
        .copied()
        .chain(cfg!(unix).then_some("new\nline.txt"));
    for n in all {
        let d = diff_of(&h.m, id, &wt, n, None, false).await.unwrap();
        assert_eq!(d.path, n);
        assert_eq!(lines(&d), ["-before", "+after"], "{n:?}");
    }
}

/// A name that is not valid UTF-8 (Linux; macOS's file systems refuse one) is asked for as the
/// UI got it, U+FFFD where its bytes could not be read, and found.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_name_that_is_not_utf8_is_found_by_how_it_reads() {
    use std::os::unix::ffi::OsStrExt;
    let repo = TestRepo::new();
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
    std::fs::write(repo.path().join(name), "before\n").unwrap();
    std::fs::write(repo.path().join("cafe.txt"), "other\n").unwrap();
    repo.commit_all("base");
    std::fs::write(repo.path().join(name), "after\n").unwrap();
    std::fs::write(repo.path().join("cafe.txt"), "other too\n").unwrap();
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let d = diff_of(
        &h.m,
        id,
        &worktree(repo.path()),
        "caf\u{FFFD}.txt",
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(lines(&d), ["-before", "+after"]);
    // Untracked, too.
    std::fs::write(
        repo.path().join(std::ffi::OsStr::from_bytes(b"n\xff.txt")),
        "x\n",
    )
    .unwrap();
    let d = diff_of(
        &h.m,
        id,
        &untracked(repo.path()),
        "n\u{FFFD}.txt",
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(lines(&d), ["+x"]);
    // Two names that read the same: which one was meant cannot be told, so neither is shown.
    std::fs::write(
        repo.path().join(std::ffi::OsStr::from_bytes(b"n\xfe.txt")),
        "tracked or not, another file\n",
    )
    .unwrap();
    let err = diff_of(
        &h.m,
        id,
        &untracked(repo.path()),
        "n\u{FFFD}.txt",
        None,
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadRequest);
    // Behind a folder that is a link, nothing is listed: refused whether or not a name there
    // reads the same.
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(
        outside
            .path()
            .join(std::ffi::OsStr::from_bytes(b"s\xe9.txt")),
        "secret\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(outside.path(), repo.path().join("out")).unwrap();
    for asked in ["out/s\u{FFFD}.txt", "out/none\u{FFFD}.txt"] {
        let err = diff_of(&h.m, id, &untracked(repo.path()), asked, None, false)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::BadRequest, "{asked}");
    }
}

/// A folder that may only be searched (not read) still leads to the file in it (Linux, where
/// its folders are opened with `O_PATH`).
#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_untracked_file_under_a_folder_that_may_only_be_searched_is_read() {
    use std::os::unix::fs::PermissionsExt;
    let repo = TestRepo::new();
    repo.commit("base");
    repo.write("locked/f.txt", "inside\n");
    let locked = repo.path().join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o311)).unwrap();
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let d = diff_of(
        &h.m,
        id,
        &untracked(repo.path()),
        "locked/f.txt",
        None,
        false,
    )
    .await;
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(lines(&d.unwrap()), ["+inside"]);
}

#[tokio::test]
async fn what_is_not_a_plain_request_is_refused() {
    let repo = TestRepo::new();
    let head = repo.commit("base");
    let other = TestRepo::new();
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    for path in ["../outside.txt", "/etc/passwd", "", "a/../../x"] {
        let err = diff_of(&h.m, id, &worktree(repo.path()), path, None, false)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::BadRequest, "{path:?}");
    }
    let err = diff_of(&h.m, id, &worktree(other.path()), "a", None, false)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadRequest);
    for to in ["HEAD", "--output=/tmp/x", &head[..7]] {
        let err = diff_of(&h.m, id, &commits(None, to), "a", None, false)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::BadRequest, "{to}");
    }
    let err = diff_of(&h.m, id, &commits(Some("--root"), &head), "a", None, false)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadRequest);
}

/// Every file under `dir` (the git directory) with its size and modification time.
#[cfg(unix)]
fn listing(
    dir: &Path,
) -> std::collections::BTreeMap<std::path::PathBuf, (u64, std::time::SystemTime)> {
    use std::collections::BTreeMap;
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let meta = e.metadata().unwrap();
            if meta.is_dir() {
                stack.push(e.path());
            } else {
                out.insert(e.path(), (meta.len(), meta.modified().unwrap()));
            }
        }
    }
    out
}

#[cfg(unix)]
#[tokio::test]
async fn nothing_of_the_repositorys_configuration_runs_and_nothing_is_written() {
    use std::os::unix::fs::PermissionsExt;
    let repo = TestRepo::new();
    let marks = tempfile::tempdir().unwrap();
    let script = |name: &str| -> String {
        let path = marks.path().join(format!("{name}.sh"));
        let mark = marks.path().join(format!("{name}.ran"));
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\ntouch '{}'\ncat \"$1\" 2>/dev/null\n",
                mark.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.display().to_string()
    };
    repo.write(".gitattributes", "*.txt diff=conv filter=mark\n");
    repo.write("a.txt", "one\n");
    repo.commit_all("base");
    // Set after the commit, so that committing ran none of them either.
    repo.git(&["config", "diff.external", &script("external")]);
    repo.git(&["config", "diff.conv.textconv", &script("textconv")]);
    repo.git(&["config", "diff.conv.command", &script("command")]);
    repo.git(&["config", "filter.mark.clean", &script("clean")]);
    repo.git(&["config", "filter.mark.smudge", &script("smudge")]);
    repo.git(&["config", "core.pager", &script("pager")]);
    repo.git(&["config", "pager.diff", &script("pagerdiff")]);
    repo.git(&["config", "diff.noprefix", "true"]);
    repo.git(&["config", "diff.relative", "true"]);
    repo.write("a.txt", "one\ntwo\n");
    // Its stat no longer what the index has: git would refresh the index if it could.
    std::thread::sleep(Duration::from_millis(1100));
    repo.write("a.txt", "one\ntwo\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    tokio::time::timeout(TIMEOUT, h.m.wait_status(id))
        .await
        .unwrap();
    let git_dir = repo.path().join(".git");
    let before = listing(&git_dir);
    let wt = worktree(repo.path());
    let d = diff_of(&h.m, id, &wt, "a.txt", None, false).await.unwrap();
    assert_eq!(
        lines(&d),
        [" one", "+two"],
        "git's own text, with a/ b/ paths"
    );
    let head = repo.git(&["rev-parse", "HEAD"]);
    let d = diff_of(&h.m, id, &commits(None, &head), "a.txt", None, false)
        .await
        .unwrap();
    assert_eq!(lines(&d), ["+one"]);
    for name in [
        "external",
        "textconv",
        "command",
        "clean",
        "smudge",
        "pager",
        "pagerdiff",
    ] {
        assert!(
            !marks.path().join(format!("{name}.ran")).exists(),
            "{name} ran"
        );
    }
    assert_eq!(listing(&git_dir), before, "nothing in .git changed");
}

#[tokio::test]
async fn a_newer_request_for_the_view_stops_the_older_one() {
    let repo = TestRepo::new();
    repo.write("a.txt", "a\n");
    repo.commit_all("base");
    repo.write("a.txt", "a\nb\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    h.m.set_diff_delay(Duration::from_secs(30));
    let wt = worktree(repo.path());
    let m = h.m.clone();
    let wt2 = wt.clone();
    let older = tokio::spawn(async move {
        m.file_diff(id, "view", &wt2, "a.txt", None, false, false)
            .await
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    // Another view is its own: it does not stop the first.
    let m = h.m.clone();
    let wt3 = wt.clone();
    let elsewhere = tokio::spawn(async move {
        m.file_diff(id, "other", &wt3, "a.txt", None, false, false)
            .await
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!older.is_finished());
    h.m.set_diff_delay(Duration::ZERO);
    let newer = diff_of(&h.m, id, &wt, "a.txt", None, false).await.unwrap();
    assert_eq!(lines(&newer), [" a", "+b"]);
    let older = tokio::time::timeout(Duration::from_secs(5), older)
        .await
        .expect("stopped at once")
        .unwrap();
    assert_eq!(older.unwrap_err().message, "Stopped.");
    assert!(!elsewhere.is_finished());
    elsewhere.abort();
}
