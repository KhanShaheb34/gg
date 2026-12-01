//! Creating a GitHub repository for a repository with no remote (`repo_create`, and the
//! accounts it offers, `repo_create_owners`), against the recording fake `gh` on the tool
//! `PATH` (`gg_core::testutil::FakeGh`): the real `gh` never runs, nothing reaches a network
//! host, and no repository is made anywhere. The fake stands in for what `gh repo create
//! --source=. --remote origin` does to the repository (it adds `origin`, an address on
//! github.com that git's `insteadOf` sends to a bare repository on disk), so gg's own push that
//! follows lands on disk.
#![cfg(unix)]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{TIMEOUT, harness};
use gg_core::dto::{InputField, OpHint, OpOutcome, OpRequest, OpStatus};
use gg_core::error::ErrorCode;
use gg_core::git::runner::CmdKind;
use gg_core::testutil::{FakeGh, FakeGhCall, TestRepo};

struct Setup {
    repo: TestRepo,
    /// What `https://github.com/octo/cat.git` (the address the fake's `origin` has) is, on disk.
    bare: Bare,
    h: common::Harness,
    id: u32,
    gh: FakeGh,
}

/// A bare repository in a temp folder of its own, deleted on drop.
struct Bare(tempfile::TempDir);

impl Bare {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        git_at(dir.path(), &["init", "-q", "--bare", "-b", "main", "."]);
        Self(dir)
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    /// The commit `rev` names there, if it names one.
    fn commit(&self, rev: &str) -> Option<String> {
        let out = std::process::Command::new("git")
            .args(["rev-parse", "--verify", "--quiet", rev])
            .current_dir(self.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }
}

fn git_at(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

/// A bare repository for the new GitHub repository to be, and `insteadOf` in `repo`'s config
/// sending `https://github.com/<owner>/<name>.git` there.
fn github_on_disk(repo: &TestRepo, owner: &str, name: &str) -> Bare {
    let bare = Bare::new();
    let url = format!("https://github.com/{owner}/{name}.git");
    repo.git(&[
        "config",
        &format!("url.{}.insteadOf", bare.path().display()),
        &url,
    ]);
    bare
}

/// What the fake `gh repo create` does to the repository it runs in: adds `origin` with the
/// repository's https address, as `gh` does with `--source=. --remote origin`.
fn adds_origin(gh: &FakeGh, owner: &str, name: &str) {
    gh.run_on(
        "repo-create",
        &format!("git remote add origin https://github.com/{owner}/{name}.git"),
    );
}

/// A repository with `commits` commits on `main` and no remote, opened with the fake `gh`.
async fn setup(commits: usize) -> Setup {
    let repo = TestRepo::new_in_subdir("my cat");
    for i in 0..commits {
        repo.commit(&format!("commit {i}"));
    }
    let bare = github_on_disk(&repo, "octo", "cat");
    let gh = FakeGh::new();
    let h = harness().await;
    h.m.set_tool_path(Some(gh.path()));
    let id = h.open(repo.path()).await.repo_id;
    Setup {
        repo,
        bare,
        h,
        id,
        gh,
    }
}

fn create(
    owner: &str,
    name: &str,
    private: bool,
    description: &str,
    push: Option<&str>,
) -> OpRequest {
    OpRequest::RepoCreate {
        host: "github.com".into(),
        owner: owner.into(),
        name: name.into(),
        private,
        description: description.into(),
        push: push.map(str::to_owned),
    }
}

fn the_one(gh: &FakeGh, prefix: &[&str]) -> FakeGhCall {
    let calls = gh.calls_of(prefix);
    assert_eq!(calls.len(), 1, "{:?}", gh.calls());
    calls.into_iter().next().unwrap()
}

fn remotes(repo: &TestRepo) -> Vec<String> {
    repo.git(&["remote"])
        .lines()
        .map(str::to_owned)
        .filter(|r| !r.is_empty())
        .collect()
}

fn open_url(out: &OpOutcome) -> Option<&str> {
    out.hints.iter().find_map(|h| match h {
        OpHint::OpenUrl { url, .. } => Some(url.as_str()),
        _ => None,
    })
}

fn retry(out: &OpOutcome) -> Option<(&str, &str)> {
    out.hints.iter().find_map(|h| match h {
        OpHint::Push { branch, remote } => Some((branch.as_str(), remote.as_str())),
        _ => None,
    })
}

fn same_dir(a: &str, b: &Path) -> bool {
    std::fs::canonicalize(a).unwrap() == std::fs::canonicalize(b).unwrap()
}

/// Private, with a description, pushing `main`: `gh repo create octo/cat --private
/// --description=… --source=. --remote origin` in the repository, as gg's write, with no
/// terminal and no prompt; then gg's own push of `main` with its upstream set. The snapshot
/// has `origin`, its branch and the upstream; the outcome opens the page gh printed; the pull
/// requests are loaded at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn made_private_and_pushed_with_its_upstream() {
    let s = setup(2).await;
    adds_origin(&s.gh, "octo", "cat");
    s.gh.reply("repo-create", 0, "https://github.com/octo/cat\n", "");
    s.gh.reply("pr-list", 0, "[]", "");
    let out =
        s.h.run(
            s.id,
            create("octo", "cat", true, "Purrs on command", Some("main")),
        )
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(out.title, "Create octo/cat on GitHub and push main");
    assert_eq!(
        out.message,
        "Created octo/cat on GitHub. Pushed main to origin, its upstream now."
    );
    assert_eq!(open_url(&out), Some("https://github.com/octo/cat"));
    assert_eq!(out.field, None);

    let call = the_one(&s.gh, &["repo", "create"]);
    assert_eq!(
        call.argv,
        [
            "repo",
            "create",
            "octo/cat",
            "--private",
            "--description=Purrs on command",
            "--source=.",
            "--remote",
            "origin"
        ]
    );
    assert!(same_dir(&call.cwd, s.repo.path()), "in the repository");
    assert!(!call.tty);
    for set in [
        "GH_PROMPT_DISABLED=1",
        "GH_NO_UPDATE_NOTIFIER=1",
        "NO_COLOR=1",
    ] {
        assert!(call.env.iter().any(|e| e == set), "{set}");
    }
    assert!(!call.env.iter().any(|e| e.starts_with("GH_HOST=")));
    assert!(call.stdin.is_empty());
    // Logged as the operation's writes: gh's, then git's push.
    let writes: Vec<(String, Vec<String>)> =
        s.h.log
            .since(0)
            .into_iter()
            .filter(|r| r.op_id == Some(out.op_id) && r.kind == CmdKind::Write)
            .map(|r| (r.program.to_string(), r.args))
            .collect();
    assert_eq!(writes[0].0, "gh");
    assert!(
        writes
            .iter()
            .any(|(p, a)| p == "git" && a.contains(&"--set-upstream".to_owned()))
    );

    assert_eq!(out.snapshot.remotes, ["origin"]);
    assert!(
        out.snapshot
            .remote_branches
            .contains(&"origin/main".to_owned())
    );
    let wt = &out.snapshot.worktrees[0];
    assert_eq!(
        wt.upstream.as_ref().map(|u| u.name.as_str()),
        Some("origin/main")
    );
    assert_eq!(
        s.bare.commit("refs/heads/main"),
        Some(s.repo.git(&["rev-parse", "main"]))
    );
    // The pull requests of the new remote are asked for at once.
    let started = Instant::now();
    while s.gh.calls_of(&["pr", "list"]).is_empty() {
        assert!(started.elapsed() < TIMEOUT, "the pull requests are loaded");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        the_one(&s.gh, &["pr", "list"])
            .argv
            .contains(&"octo/cat".to_owned())
    );
}

/// Public, no description, no push: just `--public`, no `--description`; `origin` is there,
/// nothing is pushed and no upstream is set.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn public_without_a_description_or_a_push() {
    let s = setup(1).await;
    adds_origin(&s.gh, "octo", "cat");
    s.gh.reply("repo-create", 0, "https://github.com/octo/cat\n", "");
    let out =
        s.h.run(s.id, create("octo", "cat", false, "  ", None))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(out.title, "Create octo/cat on GitHub");
    assert_eq!(
        out.message,
        "Created octo/cat on GitHub. It is this repository's origin; nothing was pushed."
    );
    assert_eq!(
        the_one(&s.gh, &["repo", "create"]).argv,
        [
            "repo",
            "create",
            "octo/cat",
            "--public",
            "--source=.",
            "--remote",
            "origin"
        ]
    );
    assert_eq!(remotes(&s.repo), ["origin"]);
    assert!(out.snapshot.worktrees[0].upstream.is_none());
    assert_eq!(s.bare.commit("refs/heads/main"), None);
}

/// An organisation as the owner: named so to gh, and the description as one argument after
/// `=` whatever it holds (a leading `-`, quotes, `$(…)`): never an option, never a shell.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_organisation_and_a_description_that_looks_like_options() {
    let s = setup(1).await;
    adds_origin(&s.gh, "acme", "cat");
    let _ = github_on_disk(&s.repo, "acme", "cat");
    s.gh.reply("repo-create", 0, "https://github.com/acme/cat\n", "");
    let nasty = "--public -d x \"quoted\" $(touch /tmp/gg-pwned) `id`";
    let out =
        s.h.run(s.id, create("acme", "cat", true, nasty, None))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    let call = the_one(&s.gh, &["repo", "create"]);
    assert_eq!(call.argv[2], "acme/cat");
    assert_eq!(call.argv[3], "--private");
    assert_eq!(call.argv[4], format!("--description={nasty}"));
    assert_eq!(call.argv.len(), 8);
    assert_eq!(open_url(&out), Some("https://github.com/acme/cat"));
}

/// A host other than github.com: GitHub because gh has credentials stored for it (asked with
/// `gh auth token --hostname`, its answer never read); the repository named with its host,
/// `GH_HOST` set and the enterprise token variables not passed on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_another_github_host() {
    let s = setup(1).await;
    s.gh.reply("auth-token", 0, "stored-credential-text\n", "");
    s.gh.run_on(
        "repo-create",
        "git remote add origin https://ghe.example.com/team/cat.git",
    );
    s.gh.reply("repo-create", 0, "https://ghe.example.com/team/cat\n", "");
    let request = OpRequest::RepoCreate {
        host: "ghe.example.com".into(),
        owner: "team".into(),
        name: "cat".into(),
        private: true,
        description: String::new(),
        push: None,
    };
    let out = s.h.run(s.id, request).await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    let call = the_one(&s.gh, &["repo", "create"]);
    assert_eq!(call.argv[2], "ghe.example.com/team/cat");
    assert!(call.env.iter().any(|e| e == "GH_HOST=ghe.example.com"));
    assert!(
        !call
            .env
            .iter()
            .any(|e| e.starts_with("GH_ENTERPRISE_TOKEN="))
    );
    assert_eq!(
        the_one(&s.gh, &["auth", "token"]).argv,
        ["auth", "token", "--hostname", "ghe.example.com"]
    );
    assert!(!out.message.contains("stored-credential-text"));
    assert_eq!(open_url(&out), Some("https://ghe.example.com/team/cat"));
}

/// A branch with no commit yet: the repository is made, nothing is pushed, and the outcome
/// says so (done, not an error).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unborn_branch_is_made_but_not_pushed() {
    let s = setup(0).await;
    adds_origin(&s.gh, "octo", "cat");
    s.gh.reply("repo-create", 0, "https://github.com/octo/cat\n", "");
    let out =
        s.h.run(s.id, create("octo", "cat", true, "", Some("main")))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.message,
        "Created octo/cat on GitHub. Nothing was pushed: main has no commits yet. Push it once you commit."
    );
    assert_eq!(remotes(&s.repo), ["origin"]);
    assert_eq!(
        s.h.log
            .since(0)
            .iter()
            .filter(|r| r.op_id == Some(out.op_id) && r.args.first().is_some_and(|a| a == "push"))
            .count(),
        0
    );
}

/// Each way gh can fail before anything is made says what happened and what to do, names the
/// field it is about (the name taken, the owner refused), and leaves the repository as it was:
/// no remote.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn failures_say_what_to_do_and_add_no_remote() {
    let s = setup(1).await;
    let cases: [(&str, &str, Option<InputField>); 5] = [
        (
            "GraphQL: Name already exists on this account (createRepository)\n",
            "acme/cat exists on GitHub already. Choose another name.",
            Some(InputField::Name),
        ),
        (
            "GraphQL: octo does not have the correct permissions to execute `CreateRepository` (createRepository)\n",
            "You cannot create repositories in acme.",
            Some(InputField::Owner),
        ),
        (
            "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com\n",
            "github.com could not be reached. Nothing was created. Check the connection, then try again.",
            None,
        ),
        (
            "To get started with GitHub CLI, please run:  gh auth login\n",
            "gh is not signed in to github.com. Run gh auth login in a terminal, then try again.",
            None,
        ),
        (
            "something unexpected\n",
            "gh could not create the repository. Something unexpected.",
            None,
        ),
    ];
    for (stderr, said, field) in cases {
        s.gh.reply("repo-create", 1, "", stderr);
        let out =
            s.h.run(s.id, create("acme", "cat", true, "", Some("main")))
                .await;
        assert_eq!(out.status, OpStatus::Failed, "{stderr}");
        assert!(out.message.starts_with(said), "{stderr}: {}", out.message);
        assert_eq!(out.field, field, "{stderr}");
        assert_eq!(retry(&out), None);
        assert!(
            out.detail.as_deref().unwrap_or("").contains(stderr.trim()),
            "gh's words kept"
        );
        assert!(remotes(&s.repo).is_empty(), "{stderr}");
        assert!(out.snapshot.remotes.is_empty());
    }
}

/// gh not installed: said as such, with where to get it; nothing runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_gh_nothing_runs() {
    let s = setup(1).await;
    let empty = tempfile::tempdir().unwrap();
    s.h.m
        .set_tool_path(Some(empty.path().as_os_str().to_owned()));
    let out =
        s.h.run(s.id, create("octo", "cat", true, "", Some("main")))
            .await;
    assert_eq!(out.status, OpStatus::Failed);
    assert!(
        out.message
            .starts_with("The GitHub CLI (gh) was not found."),
        "{}",
        out.message
    );
    assert!(out.message.contains("cli.github.com"));
    assert!(s.gh.calls().is_empty());
    assert!(remotes(&s.repo).is_empty());
}

/// A repository with `origin` already: refused before gh is asked anything.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refused_when_origin_exists() {
    let s = setup(1).await;
    s.repo.git(&[
        "remote",
        "add",
        "origin",
        "https://github.com/octo/other.git",
    ]);
    let out =
        s.h.run(s.id, create("octo", "cat", true, "", Some("main")))
            .await;
    assert_eq!(out.status, OpStatus::Failed);
    assert_eq!(
        out.message,
        "Nothing was created. This repository has a remote named origin already."
    );
    assert!(s.gh.calls_of(&["repo"]).is_empty());
    assert_eq!(
        s.repo.git(&["remote", "get-url", "origin"]),
        "https://github.com/octo/other.git"
    );
}

/// A request gh must never see is refused before anything runs or is written: a name GitHub
/// would not take (`bad_name`, about the name), an owner or a host that is not one, a
/// description of two lines.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bad_requests_are_refused_before_anything_runs() {
    let s = setup(1).await;
    let mark = s.h.last_log_id();
    for (request, code, field) in [
        (
            create("octo", "my cat", true, "", None),
            ErrorCode::BadName,
            Some(InputField::Name),
        ),
        (
            create("octo", "-x", true, "", None),
            ErrorCode::BadName,
            Some(InputField::Name),
        ),
        (
            create("octo", "cat.git", true, "", None),
            ErrorCode::BadName,
            Some(InputField::Name),
        ),
        (
            create("-octo", "cat", true, "", None),
            ErrorCode::BadRequest,
            Some(InputField::Owner),
        ),
        (
            create("octo/x", "cat", true, "", None),
            ErrorCode::BadRequest,
            Some(InputField::Owner),
        ),
        (
            create("octo", "cat", true, "two\nlines", None),
            ErrorCode::BadRequest,
            None,
        ),
        (
            create("octo", "cat", true, "", Some("-f")),
            ErrorCode::BadName,
            None,
        ),
        (
            OpRequest::RepoCreate {
                host: "-oProxyCommand=x".into(),
                owner: "octo".into(),
                name: "cat".into(),
                private: true,
                description: String::new(),
                push: None,
            },
            ErrorCode::BadRequest,
            None,
        ),
    ] {
        let e = s.h.m.run_op(s.id, request.clone(), &[]).await.unwrap_err();
        assert_eq!(e.code, code, "{request:?}: {}", e.message);
        if field.is_some() {
            assert_eq!(e.field, field, "{request:?}");
        }
    }
    assert!(s.gh.calls().is_empty());
    assert!(s.h.writes_since(mark).is_empty());
    assert!(remotes(&s.repo).is_empty());
}

/// Made, but the push failed (origin's address leads nowhere): the outcome says the
/// repository exists, why the push failed, and offers the push again and the page; `origin`
/// is kept. Pushed again once it can be, it goes through with its upstream set.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn made_but_the_push_failed_keeps_origin_and_offers_it_again() {
    let s = setup(1).await;
    let nowhere = tempfile::tempdir().unwrap();
    let missing = nowhere.path().join("gone.git");
    s.repo.git(&[
        "config",
        &format!("url.{}.insteadOf", missing.display()),
        "https://github.com/octo/dog.git",
    ]);
    adds_origin(&s.gh, "octo", "dog");
    s.gh.reply("repo-create", 0, "https://github.com/octo/dog\n", "");
    let out =
        s.h.run(s.id, create("octo", "dog", true, "", Some("main")))
            .await;
    assert_eq!(out.status, OpStatus::Failed, "{out:#?}");
    assert!(
        out.message
            .starts_with("Created octo/dog on GitHub, but the push failed."),
        "{}",
        out.message
    );
    assert_eq!(retry(&out), Some(("main", "origin")));
    assert_eq!(open_url(&out), Some("https://github.com/octo/dog"));
    assert_eq!(out.snapshot.remotes, ["origin"]);
    assert!(out.snapshot.worktrees[0].upstream.is_none());

    // The way forward: the push, as the notice's button sends it.
    let bare = Bare::new();
    s.repo.git(&[
        "config",
        &format!("url.{}.insteadOf", bare.path().display()),
        "https://github.com/octo/dog.git",
    ]);
    s.repo.git(&[
        "config",
        "--unset",
        &format!("url.{}.insteadOf", missing.display()),
    ]);
    let again =
        s.h.run(
            s.id,
            OpRequest::Push {
                branch: "main".into(),
                remote: "origin".into(),
                to: None,
                force: false,
            },
        )
        .await;
    assert_eq!(again.status, OpStatus::Done, "{again:#?}");
    assert_eq!(
        again.snapshot.worktrees[0]
            .upstream
            .as_ref()
            .map(|u| u.name.as_str()),
        Some("origin/main")
    );
}

/// Runs `request`, waits until the fake gh's `repo create` has started, and stops the
/// operation; its outcome.
async fn stopped_while_gh_runs(s: &Setup, request: OpRequest) -> OpOutcome {
    let run = tokio::spawn({
        let m = s.h.m.clone();
        let id = s.id;
        async move { m.run_op(id, request, &[]).await }
    });
    let running =
        s.h.sink
            .wait_for(TIMEOUT, |n, v| {
                n == "repo-changed" && v["repoId"] == s.id && v["op"].is_object()
            })
            .await
            .expect("it runs");
    let op_id = running.1["op"]["id"].as_u64().unwrap();
    let started = Instant::now();
    while !s
        .gh
        .calls_of(&["repo", "create"])
        .iter()
        .any(|c| c.started.is_some())
    {
        assert!(started.elapsed() < TIMEOUT, "gh started");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // The fake's own step (adding origin) has had its time.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(s.h.m.stop_op(s.id, op_id).unwrap());
    tokio::time::timeout(TIMEOUT, run)
        .await
        .expect("ends once stopped")
        .unwrap()
        .unwrap()
}

/// Stopped while gh runs, before it added `origin`: no remote, and the outcome says GitHub may
/// have made it all the same, with its page to look. Nothing is pushed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stopped_before_gh_added_origin() {
    let s = setup(1).await;
    s.gh.slow("repo-create", 30);
    let out = stopped_while_gh_runs(&s, create("octo", "cat", true, "", Some("main"))).await;
    assert_eq!(out.status, OpStatus::Failed, "{out:#?}");
    assert_eq!(
        out.message,
        "Stopped. GitHub may have created octo/cat before gh was stopped: look there before trying again."
    );
    assert_eq!(open_url(&out), Some("https://github.com/octo/cat"));
    assert_eq!(retry(&out), None);
    assert!(remotes(&s.repo).is_empty());
    assert!(out.snapshot.remotes.is_empty());
}

/// Stopped once gh had added `origin` (it made the repository): said as made, the push
/// offered, `origin` kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stopped_after_gh_added_origin() {
    let s = setup(1).await;
    adds_origin(&s.gh, "octo", "cat");
    s.gh.slow("repo-create", 30);
    let out = stopped_while_gh_runs(&s, create("octo", "cat", true, "", Some("main"))).await;
    assert_eq!(out.status, OpStatus::Failed, "{out:#?}");
    assert_eq!(
        out.message,
        "Created octo/cat on GitHub; stopped before the push. It is this repository's origin now."
    );
    assert_eq!(retry(&out), Some(("main", "origin")));
    assert_eq!(out.snapshot.remotes, ["origin"]);
}

/// gh said it made the repository but could not add the remote: said so, with its page;
/// nothing pushed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn made_but_not_added_as_origin() {
    let s = setup(1).await;
    s.gh.reply(
        "repo-create",
        1,
        "https://github.com/octo/cat\n",
        "X Unable to add remote \"origin\"\n",
    );
    let out =
        s.h.run(s.id, create("octo", "cat", true, "", Some("main")))
            .await;
    assert_eq!(out.status, OpStatus::Failed);
    assert!(
        out.message
            .starts_with("Created octo/cat on GitHub, but not as this repository's origin."),
        "{}",
        out.message
    );
    assert_eq!(open_url(&out), Some("https://github.com/octo/cat"));
    assert!(remotes(&s.repo).is_empty());
}

/// The accounts offered: one read-only `gh api graphql` (the GgOwners query) for github.com, in
/// a folder of no repository; the login and the organisations it can create repositories in.
/// gh signed out and gh missing are said as elsewhere. Nothing is written.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_accounts_offered() {
    let s = setup(1).await;
    let mark = s.h.last_log_id();
    s.gh.reply(
        "gql-owners",
        0,
        r#"{"data":{"viewer":{"login":"octo","organizations":{"nodes":[
            {"login":"acme","viewerCanCreateRepositories":true},
            {"login":"readers","viewerCanCreateRepositories":false}]}}}}"#,
        "",
    );
    let owners = s.h.m.repo_create_owners().await;
    assert_eq!(owners.len(), 1);
    assert_eq!(owners[0].host, "github.com");
    assert_eq!(owners[0].login.as_deref(), Some("octo"));
    assert_eq!(owners[0].orgs, ["acme"]);
    let call = the_one(&s.gh, &["api", "graphql"]);
    assert_eq!(
        &call.argv[..5],
        ["api", "graphql", "--hostname", "github.com", "-f"]
    );
    assert!(call.argv[5].starts_with("query=query GgOwners"));
    assert!(!same_dir(&call.cwd, s.repo.path()));
    assert!(s.h.writes_since(mark).is_empty());

    s.gh.reply(
        "gql-owners",
        4,
        "",
        "To get started with GitHub CLI, please run:  gh auth login\n",
    );
    let owners = s.h.m.repo_create_owners().await;
    assert_eq!(
        owners[0].message.as_deref(),
        Some("gh is not signed in to github.com. Run gh auth login in a terminal, then try again.")
    );
    assert_eq!(
        serde_json::to_value(&owners[0]).unwrap()["problem"],
        "signed_out"
    );

    let empty = tempfile::tempdir().unwrap();
    s.h.m
        .set_tool_path(Some(empty.path().as_os_str().to_owned()));
    let owners = s.h.m.repo_create_owners().await;
    assert_eq!(
        serde_json::to_value(&owners[0]).unwrap()["problem"],
        "no_gh"
    );
    assert!(remotes(&s.repo).is_empty());
}

/// gh added `origin` and then failed (the connection broke as GitHub answered): made, said so,
/// the push offered. Without `origin`, a broken connection says GitHub may have made it, with
/// its page to look at; never "nothing was created".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_broken_connection_after_the_request_may_have_made_it() {
    let s = setup(1).await;
    let reset = "Post \"https://api.github.com/graphql\": read tcp 10.0.0.2:50000->10.0.0.9:443: read: connection reset by peer\n";
    s.gh.reply("repo-create", 1, "", reset);
    let out =
        s.h.run(s.id, create("octo", "cat", true, "", Some("main")))
            .await;
    assert_eq!(out.status, OpStatus::Failed);
    assert_eq!(
        out.message,
        "github.com stopped answering. GitHub may have created octo/cat all the same: look there before trying again."
    );
    assert_eq!(open_url(&out), Some("https://github.com/octo/cat"));
    assert_eq!(retry(&out), None);
    assert!(remotes(&s.repo).is_empty());

    adds_origin(&s.gh, "octo", "cat");
    let out =
        s.h.run(s.id, create("octo", "cat", true, "", Some("main")))
            .await;
    assert_eq!(out.status, OpStatus::Failed, "{out:#?}");
    assert_eq!(
        out.message,
        "Created octo/cat on GitHub, but gh did not finish. It is this repository's origin now; nothing was pushed."
    );
    assert_eq!(retry(&out), Some(("main", "origin")));
    assert_eq!(out.snapshot.remotes, ["origin"]);
}

/// A branch that tracked another remote's branch (no `origin`): once pushed, its upstream is
/// `origin`'s, as the dialog says.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_upstream_becomes_origins_even_when_it_had_another() {
    let s = setup(1).await;
    let other = Bare::new();
    s.repo.git(&[
        "remote",
        "add",
        "upstream",
        &other.path().display().to_string(),
    ]);
    s.repo.git(&["push", "-q", "-u", "upstream", "main"]);
    adds_origin(&s.gh, "octo", "cat");
    s.gh.reply("repo-create", 0, "https://github.com/octo/cat\n", "");
    let out =
        s.h.run(s.id, create("octo", "cat", true, "", Some("main")))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.message,
        "Created octo/cat on GitHub. Pushed main to origin, its upstream now."
    );
    assert_eq!(
        s.repo
            .git(&["rev-parse", "--abbrev-ref", "main@{upstream}"]),
        "origin/main"
    );
}
