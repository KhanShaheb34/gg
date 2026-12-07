//! Integration tests for what changes commits already made and takes operations back
//! (`run_op`): amend, edit a commit's message, squash, move, discard, stash chosen files and
//! undo, against real temp repositories.

use std::fs;

use gg_core::dto::{DangerKind, OpHint, OpOutcome, OpRequest, OpStatus, ResetMode, Undo, UndoHow};
use gg_core::error::ErrorCode;
use gg_core::testutil::TestRepo;

mod common;
use common::*;

fn strings(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|p| (*p).to_owned()).collect()
}

fn amend(paths: &[&str], message: &str) -> OpRequest {
    OpRequest::Commit {
        paths: strings(paths),
        message: message.to_owned(),
        push: false,
        empty: false,
        amend: true,
        expect_head: here(),
        expect_worktree: here_wt(),
    }
}

fn commit(paths: &[&str], message: &str) -> OpRequest {
    OpRequest::Commit {
        paths: strings(paths),
        message: message.to_owned(),
        push: false,
        empty: false,
        amend: false,
        expect_head: here(),
        expect_worktree: here_wt(),
    }
}

fn edit_message(hash: &str, message: &str) -> OpRequest {
    OpRequest::EditMessage {
        hash: hash.to_owned(),
        message: message.to_owned(),
        expect_head: here(),
        expect_worktree: here_wt(),
    }
}

fn squash(hash: &str, message: &str) -> OpRequest {
    OpRequest::SquashCommit {
        hash: hash.to_owned(),
        message: message.to_owned(),
        expect_head: here(),
        expect_worktree: here_wt(),
    }
}

fn move_commit(hash: &str, up: bool) -> OpRequest {
    OpRequest::MoveCommit {
        hash: hash.to_owned(),
        up,
        expect_head: here(),
        expect_worktree: here_wt(),
    }
}

fn discard(paths: &[&str]) -> OpRequest {
    OpRequest::Discard {
        paths: strings(paths),
        expect_worktree: here_wt(),
    }
}

fn undo_of(out: &OpOutcome) -> Option<Undo> {
    out.hints.iter().find_map(|h| match h {
        OpHint::Undo { undo } => Some(undo.clone()),
        _ => None,
    })
}

fn undo(out: &OpOutcome) -> OpRequest {
    OpRequest::Undo {
        undo: undo_of(out).expect("the outcome offers an undo"),
        expect_worktree: here_wt(),
    }
}

fn read(repo: &TestRepo, rel: &str) -> String {
    fs::read_to_string(repo.path().join(rel)).unwrap()
}

/// A commit that sets `file` to `text`, with `message`.
fn change(repo: &TestRepo, file: &str, text: &str, message: &str) -> String {
    repo.write(file, text);
    repo.git(&["add", "--", file]);
    repo.git(&["commit", "-q", "-m", message]);
    repo.git(&["rev-parse", "HEAD"])
}

/// The subjects from HEAD back, newest first.
fn subjects(repo: &TestRepo) -> Vec<String> {
    repo.git(&["log", "--format=%s"])
        .lines()
        .map(str::to_owned)
        .collect()
}

/// `git status --porcelain`, its columns kept (only the end trimmed).
fn status(repo: &TestRepo) -> String {
    let out = std::process::Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(repo.path())
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

// ---- Amend ----

#[tokio::test]
async fn amend_without_files_changes_only_the_message() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    let old = change(&repo, "a.txt", "two\n", "secnd");
    let author_date = repo.git(&["log", "-1", "--format=%an|%ae|%ad"]);
    // An uncommitted change, one of it staged: neither is touched.
    repo.write("b.txt", "staged\n");
    repo.git(&["add", "b.txt"]);
    repo.write("a.txt", "three\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h.run(id, amend(&[], "second\n\nWith a body.")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(out.title, "Amend the last commit on main");
    assert!(
        out.message.starts_with("Amended the last commit"),
        "{}",
        out.message
    );
    let new = repo.git(&["rev-parse", "HEAD"]);
    assert_ne!(new, old);
    assert_eq!(out.committed.as_deref(), Some(new.as_str()));
    assert_eq!(
        repo.git(&["log", "-1", "--format=%B"]),
        "second\n\nWith a body."
    );
    assert_eq!(
        repo.git(&["log", "-1", "--format=%an|%ae|%ad"]),
        author_date
    );
    assert_eq!(
        repo.git(&["rev-parse", "HEAD^{tree}"]),
        repo.git(&["rev-parse", &format!("{old}^{{tree}}")])
    );
    assert_eq!(subjects(&repo), ["second", "first"]);
    assert_eq!(status(&repo), " M a.txt\nA  b.txt");
    assert!(!out.hints.iter().any(|h| matches!(h, OpHint::Push { .. })));

    // Undo: the commit as it was.
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), old);
    assert_eq!(status(&repo), " M a.txt\nA  b.txt");
}

#[tokio::test]
async fn amend_adds_the_ticked_files_to_the_last_commit() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    let old = change(&repo, "a.txt", "two\n", "second");
    repo.write("a.txt", "three\n");
    repo.write("new.txt", "new\n");
    repo.write("other.txt", "left alone\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h.run(id, amend(&["a.txt", "new.txt"], "second")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert!(
        out.message
            .starts_with("Amended the last commit with 2 files"),
        "{}",
        out.message
    );
    assert_eq!(subjects(&repo), ["second", "first"]);
    assert_eq!(repo.git(&["show", "HEAD:a.txt"]), "three");
    assert_eq!(repo.git(&["show", "HEAD:new.txt"]), "new");
    assert_eq!(status(&repo), "?? other.txt");

    // Undo: the commit as it was, and the files changed again.
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), old);
    assert_eq!(read(&repo, "a.txt"), "three\n");
    assert_eq!(read(&repo, "new.txt"), "new\n");
    assert_eq!(repo.git(&["show", "HEAD:a.txt"]), "two");
}

#[tokio::test]
async fn amending_a_pushed_commit_asks_first() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    let _origin = repo.clone_as_remote();
    let pushed = repo.git(&["rev-parse", "HEAD"]);
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h.run(id, amend(&[], "first, reworded")).await;
    assert_eq!(out.status, OpStatus::NeedsConfirmation, "{out:?}");
    assert_eq!(out.dangers.len(), 1);
    assert_eq!(out.dangers[0].kind, DangerKind::RewritePushed);
    assert!(
        out.dangers[0].message.contains("is already on origin/main"),
        "{}",
        out.dangers[0].message
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), pushed);

    let out = h
        .run_confirmed(
            id,
            amend(&[], "first, reworded"),
            &[DangerKind::RewritePushed],
        )
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(subjects(&repo), ["first, reworded"]);
}

#[tokio::test]
async fn amend_is_refused_where_it_cannot_apply() {
    let repo = TestRepo::new();
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    // No commit yet.
    let out = h.run(id, amend(&[], "m")).await;
    assert_eq!(out.status, OpStatus::Failed, "{out:?}");
    assert!(out.message.contains("no commit yet"), "{}", out.message);

    // Neither with a push nor as an empty commit.
    for (push, empty) in [(true, false), (false, true)] {
        let request = OpRequest::Commit {
            paths: Vec::new(),
            message: "m".into(),
            push,
            empty,
            amend: true,
            expect_head: here(),
            expect_worktree: here_wt(),
        };
        let err = h.m.run_op(id, request, &[]).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::BadRequest, "{err:?}");
    }
}

// ---- Edit a commit's message ----

#[tokio::test]
async fn edit_message_changes_an_older_commit_and_nothing_else() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    repo.git(&[
        "-c",
        "user.name=Someone Else",
        "-c",
        "user.email=else@example.com",
        "commit",
        "-q",
        "--allow-empty",
        "--date=2001-02-03T04:05:06+0700",
        "-m",
        "secnd\n\nIts body.",
    ]);
    let target = repo.git(&["rev-parse", "HEAD"]);
    change(&repo, "b.txt", "b\n", "third");
    let old_tip = change(&repo, "c.txt", "c\n", "fourth");
    let authors_before = repo.git(&["log", "--format=%an|%ae|%ai|%T"]);
    repo.write("a.txt", "uncommitted\n");
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "staged.txt"]);
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h
        .run(id, edit_message(&target, "second \n\n\nIts body.\n\n"))
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(out.title, format!("Edit the message of {}", &target[..8]));
    assert!(
        out.message.starts_with("Changed the message"),
        "{}",
        out.message
    );
    assert_eq!(subjects(&repo), ["fourth", "third", "second", "first"]);
    assert_eq!(
        repo.git(&["log", "-1", "--format=%B", "HEAD~2"]),
        "second\n\nIts body."
    );
    // Authors, author dates and trees are what they were, commit for commit.
    assert_eq!(
        repo.git(&["log", "--format=%an|%ae|%ai|%T"]),
        authors_before
    );
    // The commit edited is the outcome's; the first commit is the same one.
    assert_eq!(
        out.committed.as_deref(),
        Some(repo.git(&["rev-parse", "HEAD~2"]).as_str())
    );
    assert_eq!(
        repo.git(&["rev-parse", "HEAD~3"]),
        repo.git(&["rev-parse", &format!("{target}^")])
    );
    // Files and the staging area are as they were.
    assert_eq!(status(&repo), " M a.txt\nA  staged.txt");
    assert_eq!(read(&repo, "a.txt"), "uncommitted\n");
    // Nothing was checked out along the way.
    assert!(!op_records(&h.log, &out).iter().any(|r| matches!(
        r.args.first().map(String::as_str),
        Some("checkout" | "rebase" | "reset")
    )),);

    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), old_tip);
    assert_eq!(status(&repo), " M a.txt\nA  staged.txt");
}

#[tokio::test]
async fn edit_message_of_the_newest_commit_works_like_any_other() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    let tip = change(&repo, "a.txt", "two\n", "secnd");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let out = h.run(id, edit_message(&tip, "second")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(subjects(&repo), ["second", "first"]);
    assert_eq!(status(&repo), "");
}

#[tokio::test]
async fn edit_message_keeps_a_messages_encoding() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    // A commit whose message is Latin-1, and says so.
    let message = repo.path().join("msg");
    fs::write(&message, b"caf\xe9\n").unwrap();
    repo.write("b.txt", "b\n");
    repo.git(&["add", "b.txt"]);
    repo.git(&[
        "-c",
        "i18n.commitEncoding=ISO-8859-1",
        "commit",
        "-q",
        "-F",
        message.to_str().unwrap(),
    ]);
    fs::remove_file(&message).unwrap();
    let latin = repo.git(&["rev-parse", "HEAD"]);
    let first = repo.git(&["rev-parse", "HEAD^"]);
    change(&repo, "c.txt", "c\n", "third");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h.run(id, edit_message(&first, "first, reworded")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    let remade = repo.git(&["rev-parse", "HEAD^"]);
    assert_ne!(remade, latin);
    let raw = std::process::Command::new("git")
        .args(["cat-file", "commit", &remade])
        .current_dir(repo.path())
        .output()
        .unwrap()
        .stdout;
    assert!(
        raw.windows(20).any(|w| w == b"encoding ISO-8859-1\n"),
        "{}",
        String::from_utf8_lossy(&raw)
    );
    assert!(raw.ends_with(b"\n\ncaf\xe9\n"));
}

#[tokio::test]
async fn history_edits_are_refused_where_they_cannot_apply() {
    let repo = TestRepo::new();
    let first = change(&repo, "a.txt", "one\n", "first");
    repo.branch("side");
    repo.checkout("side");
    let on_side = change(&repo, "s.txt", "s\n", "on side");
    repo.checkout("main");
    let before_merge = change(&repo, "b.txt", "b\n", "second");
    repo.merge("side");
    let merge = repo.git(&["rev-parse", "HEAD"]);
    let after_merge = change(&repo, "c.txt", "c\n", "after the merge");
    repo.branch("elsewhere");
    repo.checkout("elsewhere");
    let not_here = change(&repo, "e.txt", "e\n", "elsewhere");
    repo.checkout("main");
    let tip = repo.git(&["rev-parse", "HEAD"]);
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    // A commit of another branch.
    let out = h.run(id, edit_message(&not_here, "x")).await;
    assert_eq!(out.status, OpStatus::Failed, "{out:?}");
    assert!(
        out.message.contains("is not a commit of main"),
        "{}",
        out.message
    );
    // A merge comes after it (on the branch's own line, and on the side that was merged).
    for hash in [&before_merge, &first, &on_side] {
        let out = h.run(id, edit_message(hash, "x")).await;
        assert_eq!(out.status, OpStatus::Failed, "{out:?}");
        assert!(out.message.contains("A merge"), "{}", out.message);
    }
    // The same message.
    let err =
        h.m.run_op(
            id,
            h.at_head(id, edit_message(&after_merge, "after the merge"))
                .await,
            &[],
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NothingToDo, "{err:?}");
    // A blank one.
    let err =
        h.m.run_op(
            id,
            h.at_head(id, edit_message(&after_merge, " \n")).await,
            &[],
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadRequest, "{err:?}");
    // A merge's own message can be edited: it keeps both parents.
    let out = h
        .run(id, edit_message(&merge, "Merge side, reworded"))
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(
        repo.git(&["log", "-1", "--format=%s|%P", "HEAD^"]),
        format!("Merge side, reworded|{before_merge} {on_side}")
    );
    // A merge is neither squashed nor moved.
    let merge = repo.git(&["rev-parse", "HEAD^"]);
    let tip_now = repo.git(&["rev-parse", "HEAD"]);
    assert_ne!(tip_now, tip);
    // (A git too old to move a commit at all says that first.)
    let move_refusal = if can_move() {
        "a merge"
    } else {
        "needs git 2.40"
    };
    for (request, why) in [
        (squash(&merge, "x"), "a merge"),
        (squash(&tip_now, "x"), "a merge"),
        (move_commit(&merge, true), move_refusal),
        (move_commit(&tip_now, false), move_refusal),
    ] {
        let out = h.run(id, request).await;
        assert_eq!(out.status, OpStatus::Failed, "{out:?}");
        assert!(out.message.contains(why), "{}", out.message);
    }
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip_now);
}

#[tokio::test]
async fn editing_a_pushed_commit_asks_first_and_an_unpushed_one_does_not() {
    let repo = TestRepo::new();
    let pushed = change(&repo, "a.txt", "one\n", "first");
    let _origin = repo.clone_as_remote();
    let local = change(&repo, "b.txt", "b\n", "second");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h.run(id, edit_message(&local, "second, reworded")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    let out = h.run(id, edit_message(&pushed, "first, reworded")).await;
    assert_eq!(out.status, OpStatus::NeedsConfirmation, "{out:?}");
    assert_eq!(out.dangers[0].kind, DangerKind::RewritePushed);
    // Squashing the unpushed one into the pushed one remakes the pushed one too.
    let local = repo.git(&["rev-parse", "HEAD"]);
    let out = h.run(id, squash(&local, "both")).await;
    assert_eq!(out.status, OpStatus::NeedsConfirmation, "{out:?}");
    assert_eq!(subjects(&repo), ["second, reworded", "first"]);
}

// ---- Squash ----

#[tokio::test]
async fn squash_makes_a_commit_and_the_one_before_it_one() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    repo.git(&[
        "-c",
        "user.name=Someone Else",
        "-c",
        "user.email=else@example.com",
        "commit",
        "-q",
        "--allow-empty",
        "--date=2001-02-03T04:05:06+0700",
        "-m",
        "second",
    ]);
    let third = change(&repo, "b.txt", "b\n", "third");
    let old_tip = change(&repo, "c.txt", "c\n", "fourth");
    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
    repo.write("a.txt", "uncommitted\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h.run(id, squash(&third, "second and third")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert!(
        out.message.starts_with("Squashed 2 commits into one"),
        "{}",
        out.message
    );
    assert_eq!(subjects(&repo), ["fourth", "second and third", "first"]);
    // The earlier one's author and date; both changes.
    assert_eq!(
        repo.git(&["log", "-1", "--format=%an|%ai", "HEAD^"]),
        "Someone Else|2001-02-03 04:05:06 +0700"
    );
    assert_eq!(
        repo.git(&["rev-parse", "HEAD^^{tree}"]),
        repo.git(&["rev-parse", &format!("{third}^{{tree}}")])
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD^{tree}"]), tree);
    assert_eq!(status(&repo), " M a.txt");

    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), old_tip);

    // The first commit has none before it.
    let first = repo.git(&["rev-parse", "HEAD~3"]);
    let out = h.run(id, squash(&first, "x")).await;
    assert_eq!(out.status, OpStatus::Failed, "{out:?}");
    assert!(
        out.message.contains("is the first commit"),
        "{}",
        out.message
    );
}

#[tokio::test]
async fn squashing_into_the_first_commit_leaves_one_commit_with_no_parent() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    let second = change(&repo, "b.txt", "b\n", "second");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let out = h.run(id, squash(&second, "all of it")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(repo.git(&["log", "--format=%s|%P"]), "all of it|");
    assert_eq!(
        repo.git(&["ls-tree", "--name-only", "HEAD"]),
        "a.txt\nb.txt"
    );
}

// ---- Move ----

/// Whether this machine's git can combine changes without a working tree.
fn can_move() -> bool {
    let out = std::process::Command::new("git")
        .arg("--version")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut parts = text
        .trim()
        .trim_start_matches("git version ")
        .split('.')
        .map(|p| p.parse::<u32>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) >= (2, 40)
}

#[tokio::test]
async fn move_swaps_a_commit_with_its_neighbour() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    let second = change(&repo, "b.txt", "b\n", "second");
    let third = change(&repo, "c.txt", "c\n", "third");
    let old_tip = change(&repo, "d.txt", "d\n", "fourth");
    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
    repo.write("a.txt", "uncommitted\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h.run(id, move_commit(&second, true)).await;
    if !can_move() {
        assert_eq!(out.status, OpStatus::Failed, "{out:?}");
        assert!(out.message.contains("needs git 2.40"), "{}", out.message);
        return;
    }
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert!(
        out.message.starts_with("Moved the commit up"),
        "{}",
        out.message
    );
    assert_eq!(subjects(&repo), ["fourth", "second", "third", "first"]);
    // Each commit still changes its own file, and all of it is what it was.
    assert_eq!(
        repo.git(&["show", "--format=", "--name-only", "HEAD~2"]),
        "c.txt"
    );
    assert_eq!(
        repo.git(&["show", "--format=", "--name-only", "HEAD~1"]),
        "b.txt"
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD^{tree}"]), tree);
    assert_eq!(status(&repo), " M a.txt");
    assert_eq!(
        out.committed.as_deref(),
        Some(repo.git(&["rev-parse", "HEAD~1"]).as_str())
    );

    // And down again: as it was (other commits, the same order).
    let second_now = repo.git(&["rev-parse", "HEAD~1"]);
    let down = h.run(id, move_commit(&second_now, false)).await;
    assert_eq!(down.status, OpStatus::Done, "{down:?}");
    assert_eq!(subjects(&repo), ["fourth", "third", "second", "first"]);
    assert_eq!(repo.git(&["rev-parse", "HEAD^{tree}"]), tree);

    // Undo of the first move is refused now (the branch has moved since), of the second not.
    let stale = h.run(id, undo(&out)).await;
    assert_eq!(stale.status, OpStatus::Failed, "{stale:?}");
    assert!(
        stale.message.contains("has moved since"),
        "{}",
        stale.message
    );
    let back = h.run(id, undo(&down)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(subjects(&repo), ["fourth", "second", "third", "first"]);
    let _ = (third, old_tip);
}

#[tokio::test]
async fn move_is_refused_where_it_cannot_apply() {
    if !can_move() {
        return;
    }
    let repo = TestRepo::new();
    let first = change(&repo, "a.txt", "one\n", "first");
    let second = change(&repo, "a.txt", "two\n", "second");
    let third = change(&repo, "a.txt", "three\n", "third");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    // Both change the same lines.
    let out = h.run(id, move_commit(&second, true)).await;
    assert_eq!(out.status, OpStatus::Failed, "{out:?}");
    assert!(
        out.message.contains("change the same lines of a.txt"),
        "{}",
        out.message
    );
    // Nothing after the newest, nothing before the first, and the first stays first.
    let out = h.run(id, move_commit(&third, true)).await;
    assert!(
        out.message.contains("is the newest commit"),
        "{}",
        out.message
    );
    let out = h.run(id, move_commit(&first, false)).await;
    assert!(
        out.message.contains("is the first commit"),
        "{}",
        out.message
    );
    let out = h.run(id, move_commit(&first, true)).await;
    assert!(out.message.contains("stays first"), "{}", out.message);
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), third);
}

// ---- Discard ----

#[tokio::test]
async fn discard_puts_files_back_as_the_last_commit_has_them_and_undo_brings_the_changes_back() {
    let repo = TestRepo::new();
    repo.write("changed.txt", "one\n");
    repo.write("deleted.txt", "here\n");
    repo.write(
        "renamed.txt",
        "a file that is renamed\nwith enough text to be found\n",
    );
    repo.write("kept.txt", "one\n");
    repo.commit_all("first");
    repo.write("changed.txt", "two\n");
    fs::remove_file(repo.path().join("deleted.txt")).unwrap();
    repo.git(&["mv", "renamed.txt", "moved.txt"]);
    repo.write("new.txt", "new\n");
    repo.write("staged new.txt", "staged\n");
    repo.git(&["add", "staged new.txt"]);
    repo.write("kept.txt", "two\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let all = [
        "changed.txt",
        "deleted.txt",
        "moved.txt",
        "new.txt",
        "staged new.txt",
    ];

    let asked = h.run(id, discard(&all)).await;
    assert_eq!(asked.status, OpStatus::NeedsConfirmation, "{asked:?}");
    assert_eq!(asked.dangers[0].kind, DangerKind::DiscardChanges);
    assert!(
        asked.dangers[0]
            .message
            .starts_with("The changes in 5 files are discarded"),
        "{}",
        asked.dangers[0].message
    );
    assert_eq!(read(&repo, "changed.txt"), "two\n");

    let out = h
        .run_confirmed(id, discard(&all), &[DangerKind::DiscardChanges])
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert!(
        out.message.starts_with("Discarded the changes in 5 files"),
        "{}",
        out.message
    );
    assert_eq!(read(&repo, "changed.txt"), "one\n");
    assert_eq!(read(&repo, "deleted.txt"), "here\n");
    assert!(repo.path().join("renamed.txt").exists());
    assert!(!repo.path().join("moved.txt").exists());
    assert!(!repo.path().join("new.txt").exists());
    assert!(!repo.path().join("staged new.txt").exists());
    // The file that was not chosen keeps its change; no stash is left in the list.
    assert_eq!(status(&repo), " M kept.txt");
    assert_eq!(repo.git(&["stash", "list"]), "");

    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(read(&repo, "changed.txt"), "two\n");
    assert!(!repo.path().join("deleted.txt").exists());
    assert!(repo.path().join("moved.txt").exists());
    assert!(!repo.path().join("renamed.txt").exists());
    assert_eq!(read(&repo, "new.txt"), "new\n");
    assert_eq!(read(&repo, "staged new.txt"), "staged\n");
    assert_eq!(read(&repo, "kept.txt"), "two\n");
}

#[tokio::test]
async fn discard_says_what_happens_to_one_file_and_takes_names_as_they_are() {
    let repo = TestRepo::new();
    repo.write("a.txt", "one\n");
    repo.write("b.txt", "one\n");
    repo.commit_all("first");
    repo.write("a.txt", "two\n");
    repo.write("b.txt", "two\n");
    // A name that is a pattern matching the others: only it goes. (Windows takes no `*` in
    // a file's name.)
    let pattern = if cfg!(windows) { "[ab].txt" } else { "*.txt" };
    repo.write(pattern, "new\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let asked = h.run(id, discard(&[pattern])).await;
    assert_eq!(
        asked.dangers[0].message,
        format!("\u{201c}{pattern}\u{201d} is a new file: discarding it deletes it.")
    );
    let out = h
        .run_confirmed(id, discard(&[pattern]), &[DangerKind::DiscardChanges])
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(status(&repo), " M a.txt\n M b.txt");

    let asked = h.run(id, discard(&["a.txt"])).await;
    assert_eq!(
        asked.dangers[0].message,
        "The changes in \u{201c}a.txt\u{201d} are discarded: it is as the last commit has it again."
    );
    // A file that changed after the question is asked about again.
    let confirmed: Vec<gg_core::dto::Confirmed> = asked
        .dangers
        .iter()
        .map(gg_core::dto::Confirmed::from)
        .collect();
    repo.write("a.txt", "three, and longer\n");
    let again = h.run_with(id, discard(&["a.txt"]), &confirmed).await;
    assert_eq!(again.status, OpStatus::NeedsConfirmation, "{again:?}");
    assert_eq!(read(&repo, "a.txt"), "three, and longer\n");

    // A file with no change now, and no file at all.
    repo.git(&["checkout", "--", "a.txt"]);
    let err =
        h.m.run_op(id, h.at_head(id, discard(&["a.txt"])).await, &[])
            .await
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::NothingToDo, "{err:?}");
    let err =
        h.m.run_op(id, h.at_head(id, discard(&[])).await, &[])
            .await
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::NothingToDo, "{err:?}");
    let err =
        h.m.run_op(id, h.at_head(id, discard(&["../out"])).await, &[])
            .await
            .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadRequest, "{err:?}");
}

// ---- Stash chosen files ----

#[tokio::test]
async fn stash_takes_only_the_chosen_files() {
    let repo = TestRepo::new();
    repo.write("a.txt", "one\n");
    repo.write("b.txt", "one\n");
    repo.commit_all("first");
    repo.write("a.txt", "two\n");
    repo.write("b.txt", "two\n");
    repo.write("new.txt", "new\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let request = OpRequest::StashSave {
        message: None,
        include_untracked: false,
        paths: strings(&["a.txt", "new.txt"]),
        expect_worktree: here_wt(),
    };
    let out = h.run(id, request).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(out.title, "Stash 2 files");
    assert!(
        out.message.starts_with("Stashed 2 files"),
        "{}",
        out.message
    );
    assert_eq!(status(&repo), " M b.txt");
    assert_eq!(read(&repo, "a.txt"), "one\n");
    assert!(
        repo.git(&["stash", "list", "--format=%s"])
            .ends_with("2 files of the changes")
    );
    assert_eq!(
        repo.git(&["stash", "show", "--name-only", "stash@{0}"]),
        "a.txt\nnew.txt"
    );
    assert!(!repo.path().join("new.txt").exists());
    // It pops like any stash.
    repo.git(&["stash", "pop", "-q"]);
    assert_eq!(read(&repo, "a.txt"), "two\n");
    assert_eq!(read(&repo, "new.txt"), "new\n");
    assert_eq!(read(&repo, "b.txt"), "two\n");
}

#[tokio::test]
async fn a_staged_deletion_and_a_file_in_a_new_folder_are_set_aside_too() {
    let repo = TestRepo::new();
    repo.write("gone.txt", "here\n");
    repo.write("kept.txt", "one\n");
    repo.commit_all("first");
    repo.git(&["rm", "-q", "gone.txt"]);
    repo.write("deep/er/new.txt", "new\n");
    repo.write("deep/stays.txt", "stays\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let paths = ["gone.txt", "deep/er/new.txt"];
    let out = h
        .run_confirmed(id, discard(&paths), &[DangerKind::DiscardChanges])
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(read(&repo, "gone.txt"), "here\n");
    // The folder the new file was alone in goes with it; one with something else stays.
    assert!(!repo.path().join("deep/er").exists());
    assert!(repo.path().join("deep/stays.txt").exists());
    assert_eq!(status(&repo), "?? deep/");
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert!(!repo.path().join("gone.txt").exists());
    assert_eq!(read(&repo, "deep/er/new.txt"), "new\n");
}

// ---- Undo ----

#[tokio::test]
async fn a_commit_can_be_taken_back_and_keeps_its_changes() {
    let repo = TestRepo::new();
    let first = change(&repo, "a.txt", "one\n", "first");
    repo.write("a.txt", "two\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h.run(id, commit(&["a.txt"], "second")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    let made = repo.git(&["rev-parse", "HEAD"]);
    assert_eq!(
        undo_of(&out),
        Some(Undo::Head {
            before: first.clone(),
            after: made,
            how: UndoHow::Soft
        })
    );
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(back.title, format!("Undo: back to {}", &first[..8]));
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), first);
    assert_eq!(read(&repo, "a.txt"), "two\n");
    // An undo offers no undo of its own, and the same one again has nothing to take back.
    assert_eq!(undo_of(&back), None);
    let again = h.run(id, undo(&out)).await;
    assert_eq!(again.status, OpStatus::Failed, "{again:?}");
}

#[tokio::test]
async fn a_first_commit_offers_no_undo() {
    let repo = TestRepo::new();
    repo.write("a.txt", "one\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let out = h.run(id, commit(&["a.txt"], "first")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(undo_of(&out), None);
}

#[tokio::test]
async fn a_merge_a_cherry_pick_and_a_reset_can_be_taken_back() {
    let repo = TestRepo::new();
    let first = change(&repo, "a.txt", "one\n", "first");
    repo.branch("side");
    repo.checkout("side");
    let side = change(&repo, "s.txt", "s\n", "on side");
    repo.checkout("main");
    repo.write("local.txt", "an uncommitted file\n");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    // A merge.
    let out = h.run(id, merge_branch("side")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert!(repo.path().join("s.txt").exists());
    assert_eq!(
        undo_of(&out),
        Some(Undo::Head {
            before: first.clone(),
            after: repo.git(&["rev-parse", "HEAD"]),
            how: UndoHow::Keep
        })
    );
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), first);
    assert!(!repo.path().join("s.txt").exists());
    assert_eq!(read(&repo, "local.txt"), "an uncommitted file\n");

    // A cherry-pick.
    let pick = OpRequest::CherryPick {
        hash: side.clone(),
        mainline: None,
        no_commit: false,
        expect_head: here(),
        expect_worktree: here_wt(),
    };
    let out = h.run(id, pick).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert!(repo.path().join("s.txt").exists());
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), first);

    // A hard reset: the commits come back.
    repo.git(&["merge", "-q", "--ff-only", "side"]);
    let out = h
        .run_confirmed(id, reset(&first, ResetMode::Hard), &[DangerKind::HardReset])
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), first);
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), side);
    assert!(repo.path().join("s.txt").exists());

    // A mixed reset: the staging area follows back, so nothing shows as changed.
    let out = h.run(id, reset(&first, ResetMode::Mixed)).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(status(&repo), "?? local.txt\n?? s.txt");
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(status(&repo), "?? local.txt");
}

#[tokio::test]
async fn a_deleted_branch_and_a_dropped_stash_can_be_brought_back() {
    let repo = TestRepo::new();
    change(&repo, "a.txt", "one\n", "first");
    repo.branch("topic");
    repo.checkout("topic");
    let tip = change(&repo, "t.txt", "t\n", "on topic");
    repo.checkout("main");
    let _origin = repo.clone_as_remote();
    repo.git(&["branch", "--set-upstream-to=origin/topic", "topic"]);
    repo.write("a.txt", "two\n");
    let stash = repo.stash(&["-m", "work in progress"]);
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;

    let out = h
        .run_confirmed(
            id,
            delete_branch("topic"),
            &[DangerKind::DeleteUnmergedBranch],
        )
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert!(!repo.git_succeeds(&["rev-parse", "--verify", "-q", "refs/heads/topic"]));
    assert_eq!(
        undo_of(&out),
        Some(Undo::Branch {
            name: "topic".into(),
            hash: tip.clone(),
            upstream: Some("origin/topic".into())
        })
    );
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(back.title, "Undo: restore branch topic");
    assert_eq!(repo.git(&["rev-parse", "topic"]), tip);
    assert_eq!(
        repo.git(&["rev-parse", "--abbrev-ref", "topic@{upstream}"]),
        "origin/topic"
    );
    // Once it is back, the same undo is refused by git and says so.
    let again = h.run(id, undo(&out)).await;
    assert_eq!(again.status, OpStatus::Failed, "{again:?}");

    let drop = OpRequest::StashDrop {
        stash: stash.clone(),
        expect_worktree: here_wt(),
    };
    let out = h.run_confirmed(id, drop, &[DangerKind::DropStash]).await;
    assert_eq!(out.status, OpStatus::Done, "{out:?}");
    assert_eq!(repo.git(&["stash", "list"]), "");
    let back = h.run(id, undo(&out)).await;
    assert_eq!(back.status, OpStatus::Done, "{back:?}");
    assert_eq!(repo.git(&["rev-parse", "refs/stash"]), stash);
    assert!(
        repo.git(&["stash", "list", "--format=%gs"])
            .ends_with("work in progress"),
        "{}",
        repo.git(&["stash", "list", "--format=%gs"])
    );
}

#[tokio::test]
async fn an_undo_is_checked_before_it_reaches_git() {
    let repo = TestRepo::new();
    repo.commit("one");
    let h = harness().await;
    let id = h.open(repo.path()).await.repo_id;
    let hash = repo.git(&["rev-parse", "HEAD"]);
    for bad in [
        Undo::Head {
            before: "main".into(),
            after: hash.clone(),
            how: UndoHow::Keep,
        },
        Undo::Branch {
            name: "-D".into(),
            hash: hash.clone(),
            upstream: None,
        },
        Undo::Stash {
            hash: "--all".into(),
            message: "m".into(),
        },
        Undo::Discard {
            kept: "HEAD".into(),
        },
    ] {
        let request = OpRequest::Undo {
            undo: bad,
            expect_worktree: here_wt(),
        };
        let err =
            h.m.run_op(id, h.at_head(id, request).await, &[])
                .await
                .unwrap_err();
        assert!(
            matches!(err.code, ErrorCode::BadRequest | ErrorCode::BadName),
            "{err:?}"
        );
    }
}
