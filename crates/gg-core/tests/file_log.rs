//! `file_history` and `file_blame` on real throwaway repositories: a file's commits through a
//! rename, from a worktree and from a commit; its lines' commits, with lines not committed
//! yet; what there is nothing to show for (a new file, a binary one, an empty repository);
//! what is refused; a filter of the repository's never runs.

mod common;

use std::path::Path;

use common::{TIMEOUT, harness};
use gg_core::dto::{BlameBody, EntryStatus, FileAt, FileBlame, FileHistory};
use gg_core::error::{CoreError, ErrorCode};
use gg_core::repo::RepoManager;
use gg_core::testutil::TestRepo;

fn worktree(path: &Path) -> FileAt {
    FileAt::Worktree {
        worktree: path.to_path_buf(),
    }
}

fn commit(hash: &str) -> FileAt {
    FileAt::Commit {
        commit: hash.to_owned(),
    }
}

async fn history(
    m: &RepoManager,
    id: u32,
    at: &FileAt,
    path: &str,
) -> Result<FileHistory, CoreError> {
    tokio::time::timeout(TIMEOUT, m.file_history(id, "history", at, path))
        .await
        .expect("answers")
}

async fn blame(m: &RepoManager, id: u32, at: &FileAt, path: &str) -> Result<FileBlame, CoreError> {
    tokio::time::timeout(TIMEOUT, m.file_blame(id, "blame", at, path))
        .await
        .expect("answers")
}

/// Twenty lines, so that a rename with one of them changed is still seen as a rename.
fn body(changed: &[(usize, &str)]) -> String {
    (1..=20)
        .map(|i| {
            changed
                .iter()
                .find(|(n, _)| *n == i)
                .map_or_else(|| format!("line {i}\n"), |(_, text)| format!("{text}\n"))
        })
        .collect()
}

/// `src/old.txt` added, changed, renamed to `src/new.txt` (one line changed with it), changed
/// again; another file committed in between. The hashes, oldest first.
fn renamed_repo() -> (TestRepo, Vec<String>) {
    let repo = TestRepo::new();
    repo.write("src/old.txt", body(&[]));
    let a = repo.commit_all("Add the file");
    repo.write("other.txt", "other\n");
    let other = repo.commit_all("Something else");
    repo.write("src/old.txt", body(&[(3, "line three")]));
    repo.git(&["add", "-A"]);
    let b = repo.commit_as("Change line 3", "Grace Hopper", "grace@example.com");
    repo.git(&["mv", "src/old.txt", "src/new.txt"]);
    repo.write("src/new.txt", body(&[(3, "line three"), (9, "line nine")]));
    let c = repo.commit_all("Rename it");
    repo.write(
        "src/new.txt",
        body(&[(3, "line three"), (9, "line nine"), (20, "the end")]),
    );
    let d = repo.commit_all("Change the end");
    (repo, vec![a, other, b, c, d])
}

#[tokio::test]
async fn a_files_history_follows_its_renames_newest_first() {
    let (repo, hashes) = renamed_repo();
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = history(&h.m, snap.repo_id, &worktree(repo.path()), "src/new.txt")
        .await
        .unwrap();
    assert!(!got.truncated);
    let subjects: Vec<&str> = got.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(
        subjects,
        [
            "Change the end",
            "Rename it",
            "Change line 3",
            "Add the file"
        ]
    );
    // The commit that touched another file is not one of them.
    assert!(got.commits.iter().all(|c| c.hash != hashes[1]));
    let renamed = &got.commits[1];
    assert_eq!(renamed.hash, hashes[3]);
    assert_eq!(renamed.status, EntryStatus::R);
    assert_eq!(renamed.path, "src/new.txt");
    assert_eq!(renamed.old_path.as_deref(), Some("src/old.txt"));
    assert_eq!(renamed.parents, vec![hashes[2].clone()]);
    // Before the rename it is listed under the name it had.
    assert_eq!(got.commits[2].path, "src/old.txt");
    assert_eq!(got.commits[2].author, "Grace Hopper");
    assert_eq!(got.commits[2].status, EntryStatus::M);
    assert_eq!(got.commits[3].status, EntryStatus::A);
    assert!(got.commits[3].parents.is_empty());
    assert!(got.commits[0].time > 0);
}

#[tokio::test]
async fn a_history_from_a_commit_stops_there() {
    let (repo, hashes) = renamed_repo();
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = history(&h.m, snap.repo_id, &commit(&hashes[2]), "src/old.txt")
        .await
        .unwrap();
    let subjects: Vec<&str> = got.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["Change line 3", "Add the file"]);
}

#[tokio::test]
async fn a_file_never_committed_and_an_empty_repository_have_no_history() {
    let repo = TestRepo::new();
    repo.write("new.txt", "new\n");
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = history(&h.m, snap.repo_id, &worktree(repo.path()), "new.txt")
        .await
        .unwrap();
    assert_eq!(got.commits, vec![]);
    let got = blame(&h.m, snap.repo_id, &worktree(repo.path()), "new.txt")
        .await
        .unwrap();
    assert_eq!(got.body, BlameBody::Missing);

    repo.write("a.txt", "a\n");
    repo.git(&["add", "a.txt"]);
    repo.git(&["commit", "-q", "-m", "Add a"]);
    let snap = h.open(repo.path()).await;
    let got = history(&h.m, snap.repo_id, &worktree(repo.path()), "new.txt")
        .await
        .unwrap();
    assert_eq!(got.commits, vec![]);
    let got = blame(&h.m, snap.repo_id, &worktree(repo.path()), "new.txt")
        .await
        .unwrap();
    assert_eq!(got.body, BlameBody::Missing);
}

#[tokio::test]
async fn a_blame_names_each_lines_commit_and_what_is_not_committed_yet() {
    let (repo, hashes) = renamed_repo();
    repo.write(
        "src/new.txt",
        body(&[
            (1, "edited now"),
            (3, "line three"),
            (9, "line nine"),
            (20, "the end"),
        ]),
    );
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = blame(&h.m, snap.repo_id, &worktree(repo.path()), "src/new.txt")
        .await
        .unwrap();
    assert_eq!(got.path, "src/new.txt");
    let BlameBody::Lines {
        commits,
        lines,
        owners,
    } = got.body
    else {
        panic!("lines expected: {:?}", got.body);
    };
    assert_eq!(lines.len(), 20);
    assert_eq!(owners.len(), 20);
    assert_eq!(lines[0], "edited now");
    assert_eq!(lines[19], "the end");
    let of = |line: usize| &commits[owners[line - 1] as usize];
    assert!(of(1).uncommitted);
    assert_eq!(of(1).author, "");
    // Followed through the rename, to the commits that wrote the lines.
    assert_eq!(of(2).hash, hashes[0]);
    assert_eq!(of(2).subject, "Add the file");
    assert_eq!(of(3).hash, hashes[2]);
    assert_eq!(of(3).author, "Grace Hopper");
    assert_eq!(of(9).hash, hashes[3]);
    assert_eq!(of(20).hash, hashes[4]);
    assert!(of(20).time > 0);
    assert!(!of(20).uncommitted);
    // Each commit once.
    let mut seen: Vec<&str> = commits.iter().map(|c| c.hash.as_str()).collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), commits.len());
}

#[tokio::test]
async fn a_blame_of_a_commit_is_the_file_as_the_commit_has_it() {
    let (repo, hashes) = renamed_repo();
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = blame(&h.m, snap.repo_id, &commit(&hashes[2]), "src/old.txt")
        .await
        .unwrap();
    let BlameBody::Lines {
        commits,
        lines,
        owners,
    } = got.body
    else {
        panic!("lines expected");
    };
    assert_eq!(lines[2], "line three");
    assert_eq!(lines[8], "line 9");
    assert_eq!(commits[owners[2] as usize].hash, hashes[2]);
    assert!(commits.iter().all(|c| !c.uncommitted));
    // The file is not in that commit under its later name.
    let got = blame(&h.m, snap.repo_id, &commit(&hashes[2]), "src/new.txt")
        .await
        .unwrap();
    assert_eq!(got.body, BlameBody::Missing);
}

#[tokio::test]
async fn a_binary_file_and_an_empty_one_say_what_they_are() {
    let repo = TestRepo::new();
    repo.write("logo.bin", [0u8, 1, 2, 0, 255, 10, 0, 7]);
    repo.write("empty.txt", "");
    repo.commit_all("Add them");
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = blame(&h.m, snap.repo_id, &worktree(repo.path()), "logo.bin")
        .await
        .unwrap();
    assert_eq!(got.body, BlameBody::Binary);
    let got = blame(&h.m, snap.repo_id, &worktree(repo.path()), "empty.txt")
        .await
        .unwrap();
    assert_eq!(
        got.body,
        BlameBody::Lines {
            commits: vec![],
            lines: vec![],
            owners: vec![]
        }
    );
}

#[tokio::test]
async fn odd_names_are_taken_as_they_are() {
    let repo = TestRepo::new();
    // (Windows takes no `*` in a file's name.)
    let name = if cfg!(windows) {
        "dir with space/-x [a] \u{e9}.txt"
    } else {
        "dir with space/-x *[a] \u{e9}.txt"
    };
    repo.write(name, "one\n");
    repo.write("dir with space/-x other.txt", "other\n");
    let first = repo.commit_all("Add odd names");
    repo.write(name, "one\ntwo\n");
    repo.commit_all("Two");
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = history(&h.m, snap.repo_id, &worktree(repo.path()), name)
        .await
        .unwrap();
    assert_eq!(got.commits.len(), 2);
    assert_eq!(got.commits[0].path, name);
    let got = blame(&h.m, snap.repo_id, &worktree(repo.path()), name)
        .await
        .unwrap();
    let BlameBody::Lines {
        commits,
        lines,
        owners,
    } = got.body
    else {
        panic!("lines expected");
    };
    assert_eq!(lines, ["one", "two"]);
    assert_eq!(commits[owners[0] as usize].hash, first);
}

#[tokio::test]
async fn what_is_not_a_path_a_commit_or_a_worktree_is_refused() {
    let (repo, _) = renamed_repo();
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let id = snap.repo_id;
    for path in ["../x", "/etc/passwd", ""] {
        let e = history(&h.m, id, &worktree(repo.path()), path)
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::BadRequest, "{path}");
        let e = blame(&h.m, id, &worktree(repo.path()), path)
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::BadRequest, "{path}");
    }
    for rev in ["HEAD", "--output=x", "main"] {
        let e = history(&h.m, id, &commit(rev), "src/new.txt")
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::BadRequest, "{rev}");
        let e = blame(&h.m, id, &commit(rev), "src/new.txt")
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::BadRequest, "{rev}");
    }
    let elsewhere = tempfile::tempdir().unwrap();
    let e = history(&h.m, id, &worktree(elsewhere.path()), "src/new.txt")
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::BadRequest);
}

#[tokio::test]
async fn a_worktrees_blame_runs_no_filter_of_the_repository() {
    let repo = TestRepo::new();
    repo.write(".gitattributes", "*.txt filter=mark\n");
    repo.write("a.txt", "one\n");
    repo.commit_all("Add a");
    let marker = repo.path().join("filter-ran");
    let script = format!("sh -c 'touch \"{}\"; cat'", marker.display());
    repo.git(&["config", "filter.mark.clean", &script]);
    repo.git(&["config", "filter.mark.smudge", &script]);
    repo.write("a.txt", "one\ntwo\n");
    // Setting the filter up may have run it.
    let _ = std::fs::remove_file(&marker);
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = blame(&h.m, snap.repo_id, &worktree(repo.path()), "a.txt")
        .await
        .unwrap();
    let BlameBody::Lines { lines, .. } = got.body else {
        panic!("lines expected");
    };
    assert_eq!(lines, ["one", "two"]);
    assert!(!marker.exists(), "a filter ran for a blame");
}

#[tokio::test]
async fn a_merge_that_resolved_the_file_anew_is_in_its_history_and_the_first_commit_always_is() {
    let repo = TestRepo::new();
    // The first commit's files are listed whatever the user's configuration says.
    repo.git(&["config", "log.showRoot", "false"]);
    repo.write("f.txt", body(&[]));
    repo.commit_all("Add f");
    repo.branch("side");
    repo.checkout("side");
    repo.write("f.txt", body(&[(5, "side five")]));
    let side = repo.commit_all("Side changes five");
    repo.checkout("main");
    repo.write("f.txt", body(&[(5, "main five")]));
    repo.commit_all("Main changes five");
    assert!(!repo.git_succeeds(&["merge", "-q", "--no-edit", "side"]));
    repo.write("f.txt", body(&[(5, "both fives")]));
    repo.git(&["add", "f.txt"]);
    repo.git(&["commit", "-q", "--no-edit"]);
    let resolved = repo.git(&["rev-parse", "HEAD"]).trim().to_owned();
    // A merge that only takes a side's version is not listed: the side's commit is.
    repo.branch("side2");
    repo.checkout("side2");
    repo.write("f.txt", body(&[(5, "both fives"), (9, "nine")]));
    repo.commit_all("Side changes nine");
    repo.checkout("main");
    repo.write("other.txt", "other\n");
    repo.commit_all("Something else");
    repo.git(&["merge", "-q", "--no-edit", "side2"]);
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = history(&h.m, snap.repo_id, &worktree(repo.path()), "f.txt")
        .await
        .unwrap();
    // (The merge's date is its own: the order is not checked.)
    let mut subjects: Vec<&str> = got.commits.iter().map(|c| c.subject.as_str()).collect();
    subjects.sort_unstable();
    assert_eq!(
        subjects,
        [
            "Add f",
            "Main changes five",
            "Merge branch 'side'",
            "Side changes five",
            "Side changes nine",
        ]
    );
    let merge = got.commits.iter().find(|c| c.hash == resolved).unwrap();
    assert_eq!(merge.parents.len(), 2);
    assert_eq!(merge.status, EntryStatus::M);
    assert_eq!(merge.path, "f.txt");
    assert!(got.commits.iter().any(|c| c.hash == side));
    let first = got.commits.last().unwrap();
    assert_eq!(
        (first.subject.as_str(), first.status),
        ("Add f", EntryStatus::A)
    );
}

#[tokio::test]
async fn a_name_with_the_historys_separators_or_a_replacement_character_is_its_own() {
    let repo = TestRepo::new();
    // (Windows takes no control character in a file's name.)
    let odd = if cfg!(windows) {
        "r file.txt"
    } else {
        "r\u{1e}fi\u{1f}le.txt"
    };
    let literal = "x\u{FFFD}y.txt";
    repo.write(odd, "one\n");
    repo.write(literal, "one\n");
    repo.commit_all("Add them");
    // A neighbour the lossy name's glob would take.
    repo.write("xay.txt", "a\n");
    repo.commit_all("Add a neighbour");
    repo.write(literal, "one\ntwo\n");
    let second = repo.commit_all("Two");
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = history(&h.m, snap.repo_id, &worktree(repo.path()), odd)
        .await
        .unwrap();
    assert_eq!(got.commits.len(), 1);
    assert_eq!(got.commits[0].path, odd);
    let got = history(&h.m, snap.repo_id, &worktree(repo.path()), literal)
        .await
        .unwrap();
    let subjects: Vec<&str> = got.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["Two", "Add them"]);
    let got = blame(&h.m, snap.repo_id, &worktree(repo.path()), literal)
        .await
        .unwrap();
    let BlameBody::Lines {
        commits,
        lines,
        owners,
    } = got.body
    else {
        panic!("lines expected: {:?}", got.body);
    };
    assert_eq!(lines, ["one", "two"]);
    assert_eq!(commits[owners[1] as usize].hash, second);
}

#[tokio::test]
async fn a_file_deleted_on_the_disk_says_so_for_its_blame() {
    let repo = TestRepo::new();
    repo.write("a.txt", "one\n");
    repo.commit_all("Add a");
    std::fs::remove_file(repo.path().join("a.txt")).unwrap();
    let h = harness().await;
    let snap = h.open(repo.path()).await;
    let got = blame(&h.m, snap.repo_id, &worktree(repo.path()), "a.txt")
        .await
        .unwrap();
    assert_eq!(got.body, BlameBody::Deleted);
    // Its history is still there.
    let got = history(&h.m, snap.repo_id, &worktree(repo.path()), "a.txt")
        .await
        .unwrap();
    assert_eq!(got.commits.len(), 1);
}
