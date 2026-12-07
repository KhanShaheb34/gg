//! Pull requests through `gh`, against a recording fake `gh` on the
//! tool `PATH` (`gg_core::testutil::FakeGh`): no test reaches a network host. The
//! repositories' remotes are GitHub addresses that `url.<bare>.insteadOf` sends to a local
//! bare repository, so fetches and pushes stay on disk while the app sees GitHub.
#![cfg(unix)]

mod common;

use std::time::Duration;

use common::{TIMEOUT, harness};
use gg_core::dto::{
    Notice, OpHint, OpRequest, OpStatus, Part, PrStatus, PrUnavailable, PullRequestState, RefKind,
    RepoSnapshot,
};
use gg_core::testutil::{FakeGh, TestRepo};
use serde_json::{Value, json};

const FIELDS: &str =
    "number,title,url,isDraft,headRefName,baseRefName,headRepositoryOwner,isCrossRepository";
const GH_URL: &str = "https://github.com/octo/cat.git";

/// A repository whose `origin` is `GH_URL` (a local bare repository underneath), opened
/// with the fake `gh` on the tool `PATH`.
struct Setup {
    repo: TestRepo,
    _origin: TestRepo,
    h: common::Harness,
    id: u32,
    gh: FakeGh,
}

/// Sends `url` to the bare repository `bare` for git, which the app still sees as `url`.
fn behind(repo: &TestRepo, url: &str, bare: &TestRepo) {
    let key = format!("url.{}.insteadOf", bare.path().display());
    repo.git(&["config", "--add", &key, url]);
}

async fn setup_with(url: &str) -> Setup {
    let repo = TestRepo::new();
    repo.commit("one");
    let origin = repo.clone_as_remote();
    repo.git(&["remote", "set-url", "origin", url]);
    behind(&repo, url, &origin);
    let gh = FakeGh::new();
    let h = harness().await;
    h.m.set_tool_path(Some(gh.path()));
    let id = h.open(repo.path()).await.repo_id;
    Setup {
        repo,
        _origin: origin,
        h,
        id,
        gh,
    }
}

async fn setup() -> Setup {
    setup_with(GH_URL).await
}

fn pr(number: u32, head: &str, owner: &str, cross: bool, draft: bool) -> Value {
    json!({
        "number": number,
        "title": format!("PR {number}"),
        "url": format!("https://github.com/octo/cat/pull/{number}"),
        "isDraft": draft,
        "headRefName": head,
        "baseRefName": "main",
        "headRepositoryOwner": {"id": "X", "login": owner},
        "isCrossRepository": cross,
    })
}

fn list(prs: &[Value]) -> String {
    Value::Array(prs.to_vec()).to_string()
}

impl Setup {
    /// Loads the pull requests as a refresh the user asks for does, and waits for the load.
    async fn load(&self) -> RepoSnapshot {
        let before = self.h.m.prs_loads(self.id);
        self.h.m.refresh_by_user(self.id).await.unwrap();
        tokio::time::timeout(TIMEOUT, self.h.m.wait_prs_loads(self.id, before))
            .await
            .expect("the pull requests load");
        self.h.m.snapshot(self.id).await.unwrap()
    }

    /// The `repo-error`s about pull requests so far.
    fn notices(&self) -> Vec<Value> {
        self.h
            .sink
            .events()
            .into_iter()
            .filter(|(n, v)| n == "repo-error" && v.get("prs").is_some())
            .map(|(_, v)| v)
            .collect()
    }

    /// The labels of every row, flattened.
    async fn labels(&self) -> Vec<gg_core::dto::RefLabel> {
        for _ in 0..100 {
            tokio::time::timeout(TIMEOUT, self.h.m.wait_loaded(self.id))
                .await
                .unwrap();
            let snap = self.h.m.snapshot(self.id).await.unwrap();
            if let Ok(page) = self.h.m.rows(self.id, snap.generation, 0, 1000).await {
                return page.rows.into_iter().flat_map(|r| r.labels).collect();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("rows could not be read");
    }
}

/// Brief, Review Focus 4: open pull requests are listed with exactly `gh pr list --state
/// open --limit 1000 --json …`, in the main worktree, without a terminal, with prompts and
/// the update notice off, no colour, nothing on stdin, and no token set by the app; each
/// branch with one gets a marker (local and remote label, worktree), a draft as a draft.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn open_pull_requests_are_listed_and_marked_on_their_branches() {
    let s = setup().await;
    s.repo.branch("feature");
    s.repo.branch("wip");
    s.repo.git(&["push", "-q", "origin", "feature", "wip"]);
    s.repo.git(&["fetch", "-q", "origin"]);
    s.gh.reply(
        "pr-list",
        0,
        &list(&[
            pr(12, "feature", "octo", false, false),
            pr(13, "wip", "octo", false, true),
        ]),
        "",
    );
    let snap = s.load().await;
    assert_eq!(snap.prs.status, PrStatus::Ready, "{:?}", snap.prs);
    assert_eq!(snap.prs.reason, None);
    assert!(snap.prs.loaded_at_ms.is_some());
    assert!(!snap.prs.partial);

    let calls = s.gh.calls();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(
        call.argv,
        [
            "pr", "list", "--repo", "octo/cat", "--state", "open", "--limit", "1000", "--json",
            FIELDS
        ]
    );
    let root = dunce::canonicalize(s.repo.path()).unwrap();
    assert_eq!(
        dunce::canonicalize(&call.cwd).unwrap(),
        root,
        "runs in the main worktree"
    );
    assert!(!call.tty, "no terminal");
    assert!(call.stdin.is_empty(), "stdin null");
    for set in [
        "GH_PROMPT_DISABLED=1",
        "GH_NO_UPDATE_NOTIFIER=1",
        "NO_COLOR=1",
    ] {
        assert!(call.env.iter().any(|e| e == set), "{set}: {:?}", call.env);
    }
    assert!(
        !call.env.iter().any(|e| e.starts_with("GH_HOST=")),
        "github.com: no GH_HOST"
    );
    for token in ["GH_TOKEN", "GITHUB_TOKEN"] {
        if std::env::var_os(token).is_none() {
            assert!(
                !call.env.iter().any(|e| e.starts_with(&format!("{token}="))),
                "{token} is never set by the app"
            );
        }
    }

    let labels = s.labels().await;
    let mark = |kind: RefKind, name: &str| {
        labels
            .iter()
            .find(|l| l.kind == kind && l.name == name)
            .and_then(|l| l.pr.as_ref())
            .map(|p| (p.number, p.state))
    };
    assert_eq!(
        mark(RefKind::Branch, "feature"),
        Some((12, PullRequestState::Open))
    );
    assert_eq!(
        mark(RefKind::Branch, "wip"),
        Some((13, PullRequestState::Draft))
    );
    assert_eq!(mark(RefKind::Branch, "main"), None);
    // The log is in the command log as gh's, masked like git's.
    let logged: Vec<_> =
        s.h.log
            .since(0)
            .into_iter()
            .filter(|r| r.program == "gh")
            .collect();
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].args[0], "pr");

    // A worktree on a branch with one shows it, in full.
    let wt = s.repo.add_worktree("feature");
    s.h.m.refresh(s.id).await.unwrap();
    let snap = s.h.m.snapshot(s.id).await.unwrap();
    let main = snap.worktrees.iter().find(|w| w.is_main).unwrap();
    assert_eq!(main.pr, None, "main has none");
    let root = |p: &std::path::Path| dunce::canonicalize(p).unwrap();
    let on_feature = snap
        .worktrees
        .iter()
        .find(|w| root(std::path::Path::new(&w.path)) == root(&wt))
        .expect("the worktree is listed");
    assert_eq!(on_feature.branch.as_deref(), Some("feature"));
    let shown = on_feature.pr.as_ref().expect("its pull request");
    assert_eq!(
        (
            shown.number,
            shown.title.as_str(),
            shown.url.as_str(),
            shown.state,
            shown.head.as_str(),
            shown.base.as_str()
        ),
        (
            12,
            "PR 12",
            "https://github.com/octo/cat/pull/12",
            PullRequestState::Open,
            "feature",
            "main"
        )
    );
}

/// The snapshot names each local branch's open pull request (`branchPrs`), whatever the graph
/// shows of the branch (a filtered-out one too), and only local branches; a pull request no
/// longer listed goes from it. Each remote's default branch, as its `HEAD` names it, is in
/// `remoteHeads` (the side panel's Pull request tab offers no pull request from it).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_snapshot_names_each_local_branchs_pull_request_and_each_remotes_default_branch() {
    let s = setup().await;
    for b in ["feature", "hidden", "plain"] {
        s.repo.branch(b);
    }
    s.repo.git(&["push", "-q", "origin", "feature", "hidden"]);
    s.repo.git(&["fetch", "-q", "origin"]);
    // Shown in the graph: main only.
    s.h.m
        .set_view_options(
            s.id,
            gg_core::dto::ViewOptions {
                branches: Some(vec!["main".into()]),
                show_remotes: false,
                show_tags: true,
                show_stashes: true,
            },
        )
        .await
        .unwrap();
    s.gh.reply(
        "pr-list",
        0,
        &list(&[
            pr(31, "feature", "octo", false, false),
            pr(32, "hidden", "octo", false, true),
        ]),
        "",
    );
    let snap = s.load().await;
    let named: Vec<(&str, u32, PullRequestState)> = snap
        .branch_prs
        .iter()
        .map(|(b, p)| (b.as_str(), p.number, p.state))
        .collect();
    assert_eq!(
        named,
        [
            ("feature", 31, PullRequestState::Open),
            ("hidden", 32, PullRequestState::Draft)
        ]
    );
    assert_eq!(snap.branch_prs["hidden"].head, "hidden");
    assert!(
        !snap.branch_prs.contains_key("origin/feature"),
        "local branches only"
    );
    let v = serde_json::to_value(&snap).unwrap();
    assert_eq!(v["branchPrs"]["feature"]["number"], 31);

    // Without a HEAD for origin (git's fetch may have set one), none; with one, the branch
    // it names, whatever its name.
    s.repo.git(&["remote", "set-head", "origin", "-d"]);
    s.h.m.refresh(s.id).await.unwrap();
    let snap = s.h.m.snapshot(s.id).await.unwrap();
    assert!(snap.remote_heads.is_empty(), "{:?}", snap.remote_heads);
    assert_eq!(
        serde_json::to_value(&snap).unwrap()["remoteHeads"],
        json!({})
    );
    s.repo.git(&["remote", "set-head", "origin", "feature"]);
    s.h.m.refresh(s.id).await.unwrap();
    let snap = s.h.m.snapshot(s.id).await.unwrap();
    assert_eq!(
        snap.remote_heads,
        std::collections::BTreeMap::from([("origin".to_owned(), "feature".to_owned())])
    );

    // Merged meanwhile: gone.
    s.h.m.set_prs_every(Duration::ZERO);
    s.gh.reply(
        "pr-list",
        0,
        &list(&[pr(32, "hidden", "octo", false, true)]),
        "",
    );
    let snap = s.load().await;
    assert_eq!(snap.branch_prs.keys().collect::<Vec<_>>(), ["hidden"]);
}

/// Forks: a pull request's head is matched to a branch only by its name AND the owner of the
/// remote the branch is pushed to; another owner's branch of the same name is not ours.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn forks_match_only_their_owners_branches() {
    let s = setup().await;
    let fork = s.repo.clone_as_remote_named("ada");
    s.repo
        .git(&["remote", "set-url", "ada", "git@github.com:ada/cat.git"]);
    behind(&s.repo, "git@github.com:ada/cat.git", &fork);
    for b in ["topic", "shared"] {
        s.repo.branch(b);
    }
    s.repo.git(&["config", "branch.topic.pushRemote", "ada"]);
    s.gh.reply(
        "pr-list",
        0,
        &list(&[
            pr(21, "topic", "ada", true, false),
            pr(22, "shared", "stranger", true, false),
            pr(23, "topic", "stranger", true, false),
        ]),
        "",
    );
    s.load().await;
    let labels = s.labels().await;
    let mark = |name: &str| {
        labels
            .iter()
            .find(|l| l.kind == RefKind::Branch && l.name == name)
            .and_then(|l| l.pr.as_ref())
            .map(|p| p.number)
    };
    assert_eq!(
        mark("topic"),
        Some(21),
        "pushed to ada's fork: ada's pull request"
    );
    assert_eq!(mark("shared"), None, "a stranger's branch of the same name");
}

/// Review Focus 4: a branch whose pull request was merged or closed shows none (only open
/// ones are listed), and Create pull request is offered again (`existing` is none).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_branch_whose_pull_request_was_merged_shows_none_and_is_offered_again() {
    let s = setup().await;
    s.repo.branch("done");
    s.gh.reply(
        "pr-list",
        0,
        &list(&[pr(5, "done", "octo", false, false)]),
        "",
    );
    s.load().await;
    assert!(
        s.labels()
            .await
            .iter()
            .any(|l| l.name == "done" && l.pr.is_some())
    );
    // Merged meanwhile: no longer open.
    s.h.m.set_prs_every(Duration::ZERO);
    s.gh.reply("pr-list", 0, "[]", "");
    s.gh.reply("pr-list-head", 0, "[]", "");
    s.load().await;
    assert!(s.labels().await.iter().all(|l| l.pr.is_none()));
    let suggested = s.h.m.pr_suggest(s.id, "done").await.unwrap();
    assert_eq!(suggested.existing, None);
    for call in s.gh.calls_of(&["pr", "list"]) {
        let state = call.argv.iter().position(|a| a == "--state").unwrap();
        assert_eq!(call.argv[state + 1], "open");
    }
}

/// Review Focus 4: `gh` not installed: unavailable (`no_gh`), said once per repository per
/// run of the app however often it loads; never a hang.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh_missing_is_unavailable_and_said_once() {
    let s = setup().await;
    let empty = tempfile::tempdir().unwrap();
    s.h.m
        .set_tool_path(Some(empty.path().as_os_str().to_owned()));
    s.h.m.set_prs_every(Duration::ZERO);
    let snap = s.load().await;
    assert_eq!(snap.prs.status, PrStatus::Unavailable);
    assert_eq!(snap.prs.reason, Some(PrUnavailable::NoGh));
    s.load().await;
    s.load().await;
    let notices = s.notices();
    assert_eq!(notices.len(), 1, "{notices:#?}");
    assert_eq!(notices[0]["prs"], "no_gh");
    assert!(
        notices[0]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("GitHub CLI (gh)")
    );
}

/// Review Focus 4: signed out (gh says so, or says to run `gh auth login`): `signed_out`;
/// another reason later in the same run is not said again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn signed_out_is_unavailable_and_said_once() {
    let s = setup().await;
    s.h.m.set_prs_every(Duration::ZERO);
    s.gh.reply(
        "pr-list",
        4,
        "",
        "To get started with GitHub CLI, please run:  gh auth login\nAlternatively, populate the GH_TOKEN environment variable with a GitHub API authentication token.\n",
    );
    let snap = s.load().await;
    assert_eq!(snap.prs.status, PrStatus::Unavailable);
    assert_eq!(snap.prs.reason, Some(PrUnavailable::SignedOut));
    s.gh.reply("pr-list", 1, "", "not logged in to github.com\n");
    s.load().await;
    s.gh.reply("pr-list", 1, "", "HTTP 502: bad gateway\n");
    let snap = s.load().await;
    assert_eq!(snap.prs.reason, Some(PrUnavailable::Failed));
    assert_eq!(s.notices().len(), 1, "said once per repository per run");
    assert_eq!(s.notices()[0]["prs"], "signed_out");
}

/// Review Focus 4: a remote not on GitHub: `not_github`. A host not GitHub by name is asked
/// of `gh` once (`gh auth token --hostname <host>`: has it credentials stored for it?); with
/// none, no other `gh` command runs, and the compare page cannot be built either.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_remote_not_on_github_never_runs_gh() {
    let s = setup_with("https://gitlab.com/octo/cat.git").await;
    s.gh.reply("auth-token", 1, "", "no oauth token found for gitlab.com\n");
    let snap = s.load().await;
    assert_eq!(snap.prs.status, PrStatus::Unavailable);
    assert_eq!(snap.prs.reason, Some(PrUnavailable::NotGithub));
    assert_eq!(s.notices().len(), 1);
    assert_eq!(s.notices()[0]["prs"], "not_github");
    let suggested = s.h.m.pr_suggest(s.id, "main").await.unwrap();
    assert_eq!(suggested.compare_url, None);
    let argv: Vec<Vec<String>> = s.gh.calls().into_iter().map(|c| c.argv).collect();
    assert_eq!(
        argv,
        [["auth", "token", "--hostname", "gitlab.com"]],
        "asked once for the run of the app, nothing else"
    );
}

/// Review Focus 4: slow (past the limit) or rate-limited after a load that worked: the
/// markers stay, marked stale (`ready` with reason `failed`, `loadedAtMs` of the list
/// shown); never a hang, and not said as unavailable. Before any load worked: unavailable.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_slow_or_rate_limited_reload_keeps_the_markers_marked_stale() {
    let s = setup().await;
    s.h.m.set_prs_every(Duration::ZERO);
    s.repo.branch("feature");
    s.gh.reply(
        "pr-list",
        0,
        &list(&[pr(3, "feature", "octo", false, false)]),
        "",
    );
    let first = s.load().await;
    let loaded_at = first.prs.loaded_at_ms;
    assert_eq!(first.prs.status, PrStatus::Ready);

    // A tight limit only once the first load worked (a loaded machine may be slow to start
    // the fake).
    s.h.m.set_gh_timeout(Duration::from_millis(800));
    s.gh.slow("pr-list", 30);
    let started = std::time::Instant::now();
    let slow = s.load().await;
    assert!(started.elapsed() < Duration::from_secs(10), "given up on");
    assert_eq!(slow.prs.status, PrStatus::Ready);
    assert_eq!(slow.prs.reason, Some(PrUnavailable::Failed));
    assert_eq!(
        slow.prs.loaded_at_ms, loaded_at,
        "stale: as of the last load"
    );
    assert!(
        s.labels()
            .await
            .iter()
            .any(|l| l.name == "feature" && l.pr.is_some())
    );

    s.gh.fast("pr-list");
    s.gh.reply(
        "pr-list",
        1,
        "",
        "GraphQL: API rate limit exceeded for user ID 1.\n",
    );
    let limited = s.load().await;
    assert_eq!(limited.prs.status, PrStatus::Ready);
    assert_eq!(limited.prs.reason, Some(PrUnavailable::Failed));
    assert_eq!(limited.prs.loaded_at_ms, loaded_at);
    assert!(s.notices().is_empty(), "a passing failure is not said");
    // The gh that hung was ended and logged as timed out.
    assert!(
        s.h.log
            .since(0)
            .iter()
            .any(|r| r.program == "gh" && r.stderr == "timed out")
    );

    // Working again: fresh.
    s.gh.reply("pr-list", 0, "[]", "");
    let fresh = s.load().await;
    assert_eq!(fresh.prs.reason, None);
    assert!(fresh.prs.loaded_at_ms >= loaded_at);

    // A first load that fails: unavailable, said.
    let t = setup().await;
    t.h.m.set_gh_timeout(Duration::from_millis(500));
    t.gh.slow("pr-list", 30);
    let snap = t.load().await;
    assert_eq!(snap.prs.status, PrStatus::Unavailable);
    assert_eq!(snap.prs.reason, Some(PrUnavailable::Failed));
    assert_eq!(t.notices().len(), 1);
}

/// Exactly 1000 listed (the limit asked for): `partial`, some markers may be missing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn as_many_as_the_limit_is_partial() {
    let s = setup().await;
    let many: Vec<Value> = (1..=1000)
        .map(|n| pr(n, &format!("b{n}"), "octo", false, false))
        .collect();
    s.gh.reply("pr-list", 0, &list(&many), "");
    let snap = s.load().await;
    assert_eq!(snap.prs.status, PrStatus::Ready);
    assert!(snap.prs.partial);
}

/// Loaded after a fetch or a refresh the user asks for, at most once per 60 s per
/// repository; a refresh without a fetch loads; the watcher alone (a change in the
/// repository) does not; a plain refresh (the window's focus) does not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn loads_go_with_fetches_and_user_refreshes_at_most_once_a_minute() {
    let s = setup().await;
    s.gh.reply("pr-list", 0, "[]", "");
    // Opening and a plain refresh load nothing.
    s.h.m.refresh(s.id).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(s.gh.calls().is_empty(), "opened and refreshed: nothing");
    // The watcher alone: a commit made in a terminal.
    s.repo.commit("outside");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(s.gh.calls().is_empty(), "the watcher alone loads nothing");

    // A refresh the user asks for, without a fetch: loads.
    s.load().await;
    assert_eq!(s.gh.calls().len(), 1);
    // Again within the minute: not.
    s.h.m.refresh_by_user(s.id).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(s.gh.calls().len(), 1, "at most once per 60 s");

    // A fetch: loads (once the minute has passed).
    s.h.m.set_prs_every(Duration::from_millis(200));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = s.h.m.prs_loads(s.id);
    s.h.m.fetch(s.id).await.unwrap();
    tokio::time::timeout(TIMEOUT, s.h.m.wait_prs_loads(s.id, before))
        .await
        .expect("loaded after the fetch");
    assert_eq!(s.gh.calls().len(), 2);
}

/// `pr_suggest`: the branch name as words for the title, with one commit as with several (as
/// Orca does); the subjects as the description; the branch's own base (here the one it was
/// made from), else gh's default branch, else the remote's HEAD, else main; `existing` asked
/// of gh for that branch.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn suggestions_come_from_the_commits_and_the_base_from_what_is_known() {
    let s = setup().await;
    s.repo.git(&["switch", "-q", "-c", "fix/pr_loading-state"]);
    s.repo.commit("Load pull requests after a fetch");
    s.gh.reply(
        "repo-view",
        0,
        r#"{"defaultBranchRef":{"name":"main"}}"#,
        "",
    );
    let one =
        s.h.m
            .pr_suggest(s.id, "fix/pr_loading-state")
            .await
            .unwrap();
    assert_eq!(
        one.title, "Pr loading state",
        "the branch's name, not the commit's subject"
    );
    assert_eq!(one.body, "- Load pull requests after a fetch");
    assert_eq!(one.base, "main");
    assert_eq!(one.existing, None);
    assert_eq!(
        one.compare_url.as_deref(),
        Some("https://github.com/octo/cat/compare/main...fix/pr_loading-state?expand=1")
    );
    let head = s.gh.calls_of(&["pr", "list"]);
    assert_eq!(
        head[0].argv,
        [
            "pr",
            "list",
            "--repo",
            "octo/cat",
            "--head",
            "fix/pr_loading-state",
            "--state",
            "open",
            "--limit",
            "1000",
            "--json",
            FIELDS
        ],
        "existing is asked for the branch itself, among as many as are listed"
    );
    assert_eq!(
        s.gh.calls_of(&["repo", "view"])[0].argv,
        ["repo", "view", "octo/cat", "--json", "defaultBranchRef"]
    );
    assert_eq!(one.base_remote.as_deref(), Some("origin"));

    s.repo.commit("Mark branches");
    s.gh.reply(
        "pr-list-head",
        0,
        &list(&[pr(9, "fix/pr_loading-state", "octo", false, false)]),
        "",
    );
    let two =
        s.h.m
            .pr_suggest(s.id, "fix/pr_loading-state")
            .await
            .unwrap();
    assert_eq!(two.title, "Pr loading state");
    assert_eq!(
        two.body,
        "- Load pull requests after a fetch\n- Mark branches"
    );
    assert_eq!(two.existing.map(|p| p.number), Some(9));

    // The branch it was made from (main, by `switch -c` there) comes before gh's default.
    s.repo.git(&["branch", "develop", "main"]);
    s.repo.git(&["push", "-q", "origin", "develop"]);
    s.repo.git(&["fetch", "-q", "origin"]);
    s.h.m.refresh(s.id).await.unwrap();
    s.gh.reply(
        "repo-view",
        0,
        r#"{"defaultBranchRef":{"name":"develop"}}"#,
        "",
    );
    assert_eq!(
        s.h.m
            .pr_suggest(s.id, "fix/pr_loading-state")
            .await
            .unwrap()
            .base,
        "main"
    );

    // A branch with nothing to go by (made at a commit, never checked out where it was made;
    // comparing by history given no time): gh's default branch.
    let at = s.repo.git(&["rev-parse", "main"]);
    s.repo.git(&["branch", "loose", &at]);
    s.h.m.set_nearest_limit(Duration::ZERO);
    s.h.m.refresh(s.id).await.unwrap();
    tokio::time::timeout(TIMEOUT, s.h.m.wait_loaded(s.id))
        .await
        .unwrap();
    assert_eq!(
        s.h.m.pr_suggest(s.id, "loose").await.unwrap().base,
        "develop"
    );
    // gh failing: the remote's HEAD.
    s.gh.reply("repo-view", 1, "", "HTTP 502\n");
    s.repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/develop",
    ]);
    s.h.m.refresh(s.id).await.unwrap();
    tokio::time::timeout(TIMEOUT, s.h.m.wait_loaded(s.id))
        .await
        .unwrap();
    assert_eq!(
        s.h.m.pr_suggest(s.id, "loose").await.unwrap().base,
        "develop"
    );
    // Nothing known: main.
    s.repo
        .git(&["symbolic-ref", "--delete", "refs/remotes/origin/HEAD"]);
    s.h.m.refresh(s.id).await.unwrap();
    tokio::time::timeout(TIMEOUT, s.h.m.wait_loaded(s.id))
        .await
        .unwrap();
    assert_eq!(s.h.m.pr_suggest(s.id, "loose").await.unwrap().base, "main");
    // Not a local branch: refused.
    assert!(s.h.m.pr_suggest(s.id, "nope").await.is_err());
    assert!(s.h.m.pr_suggest(s.id, "-x").await.is_err());
}

fn create(branch: &str, base: &str, title: &str, body: &str, draft: bool) -> OpRequest {
    OpRequest::PrCreate {
        branch: branch.into(),
        base: base.into(),
        base_remote: None,
        title: title.into(),
        body: body.into(),
        draft,
        compare_page: false,
    }
}

/// `create`, as the Pull request tab sends it when it promised the compare page.
fn create_on_compare_page(branch: &str) -> OpRequest {
    OpRequest::PrCreate {
        branch: branch.into(),
        base: "main".into(),
        base_remote: None,
        title: branch.into(),
        body: String::new(),
        draft: false,
        compare_page: true,
    }
}

/// The Pull request tab said the compare page (gh was not there when the
/// list was loaded); gh installed since must not make a pull request the user never saw.
/// The request carries the mode, and the core never runs gh in that mode.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_compare_page_the_dialog_promised_never_runs_gh() {
    let s = setup().await;
    s.repo.branch("feature");
    let out = s.h.run(s.id, create_on_compare_page("feature")).await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.message,
        "Pushed feature to origin. Finish the pull request on GitHub."
    );
    assert!(
        matches!(&out.hints[..], [OpHint::OpenUrl { url, .. }] if url.contains("/compare/")),
        "{:?}",
        out.hints
    );
    assert!(s.gh.calls_of(&["pr", "create"]).is_empty(), "gh never ran");
}

/// After "no gh" (or signed out), the user's own refresh asks gh
/// again at once, whatever the minute between loads says: the dialog does it when it opens,
/// so a gh installed or signed in meanwhile shows the real form.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_users_refresh_asks_gh_again_at_once_after_it_was_unavailable() {
    let s = setup().await;
    let empty = tempfile::tempdir().unwrap();
    s.h.m
        .set_tool_path(Some(empty.path().as_os_str().to_owned()));
    s.h.m.set_prs_every(Duration::from_secs(600));
    let snap = s.load().await;
    assert_eq!(snap.prs.reason, Some(PrUnavailable::NoGh));
    // gh installed meanwhile.
    s.h.m.set_tool_path(Some(s.gh.path()));
    s.gh.reply("pr-list", 0, &list(&[]), "");
    let snap = s.load().await;
    assert_eq!(
        snap.prs.status,
        gg_core::dto::PrStatus::Ready,
        "{:?}",
        snap.prs
    );
}

/// `gh` signed out at create time, after the form was filled in:
/// the compare page gets the title and description typed, so nothing is lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_compare_page_fallback_keeps_the_title_and_description() {
    let s = setup().await;
    s.repo.branch("feature");
    s.gh.reply(
        "pr-create",
        4,
        "",
        "To get started with GitHub CLI, please run:  gh auth login\n",
    );
    let out =
        s.h.run(
            s.id,
            create(
                "feature",
                "main",
                "Fix the cat & dog",
                "Line one\nLine 2 #3",
                false,
            ),
        )
        .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.hints,
        [OpHint::OpenUrl {
            url: "https://github.com/octo/cat/compare/main...feature?expand=1\
                  &title=Fix%20the%20cat%20%26%20dog&body=Line%20one%0ALine%202%20%233"
                .into(),
            label: "Open the compare page".into()
        }]
    );
}

/// Remembers the pull request base given, as the app's store does.
#[derive(Default)]
struct Memory(std::sync::Mutex<std::collections::HashMap<String, String>>);

impl gg_core::repo::WorktreeMemory for Memory {
    fn remembered(&self, _root: &std::path::Path) -> Option<std::path::PathBuf> {
        None
    }
    fn remember(&self, _root: &std::path::Path, _worktree: Option<&std::path::Path>) {}
    fn pr_base(&self, _root: &std::path::Path, branch: &str) -> Option<String> {
        self.0.lock().unwrap().get(branch).cloned()
    }
    fn remember_pr_base(&self, _root: &std::path::Path, branch: &str, base: &str) {
        self.0
            .lock()
            .unwrap()
            .insert(branch.to_owned(), base.to_owned());
    }
}

/// `pr_create`: a branch with no namesake on the remote is pushed first (with its
/// upstream set), then `gh pr create --head <b> --base <base> --title <t> --body-file -`
/// (`--draft` when asked) with the description on its stdin, byte for byte; the outcome
/// carries the address and an `open_url` hint; the base is remembered; the list reloads at
/// once, whatever the minute; no working directory is needed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pull_request_is_made_after_the_push_with_the_body_on_stdin() {
    let s = setup().await;
    let memory = std::sync::Arc::new(Memory::default());
    s.h.m.set_worktree_memory(memory.clone());
    s.gh.reply("pr-list", 0, "[]", "");
    s.load().await;
    s.repo.git(&["switch", "-q", "-c", "feature/x"]);
    s.repo.commit("Feature");
    s.repo.git(&["switch", "-q", "main"]);
    s.gh.reply(
        "pr-create",
        0,
        "Warning: 2 uncommitted changes\nhttps://github.com/octo/cat/pull/42\n",
        "",
    );
    s.gh.reply(
        "pr-list",
        0,
        &list(&[pr(42, "feature/x", "octo", false, true)]),
        "",
    );
    let body = "Why:\n- `gh` and \"quotes\" $(not run) \u{e9}\n\nLast line, no newline";
    let loads = s.h.m.prs_loads(s.id);
    let out =
        s.h.run(s.id, create("feature/x", "main", "Add x", body, true))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    // A headline, and under it the branch into its base and the push, each name once; never
    // the address, which the notice's buttons open and copy.
    assert_eq!(
        out.notice,
        Notice {
            title: vec![Part::Text("Draft pull request #42 opened".into())],
            note: vec![
                Part::Ref("feature/x".into()),
                Part::Text(" \u{2192} ".into()),
                Part::Ref("main".into()),
                Part::Text(" \u{b7} pushed to origin".into()),
            ],
        }
    );
    assert_eq!(
        out.message,
        "Draft pull request #42 opened. feature/x into main, pushed to origin."
    );
    assert!(!out.message.contains("https://"), "{}", out.message);
    assert_eq!(
        out.hints,
        [OpHint::OpenUrl {
            url: "https://github.com/octo/cat/pull/42".into(),
            label: "Open pull request".into()
        }]
    );
    // Pushed to its namesake, upstream set.
    assert_eq!(
        s.repo.git(&["rev-parse", "refs/remotes/origin/feature/x"]),
        s.repo.git(&["rev-parse", "feature/x"])
    );
    assert_eq!(s.repo.git(&["config", "branch.feature/x.remote"]), "origin");
    // The steps are said, for the dialog waiting on it.
    let steps: Vec<String> =
        s.h.sink
            .events()
            .into_iter()
            .filter(|(n, v)| n == "op-progress" && v["opId"] == out.op_id)
            .map(|(_, v)| v["line"].as_str().unwrap_or_default().to_owned())
            .filter(|l| l.ends_with('…'))
            .collect();
    assert_eq!(
        steps,
        [
            "Pushing feature/x to origin/feature/x…",
            "Creating the pull request…"
        ]
    );
    let made = s.gh.calls_of(&["pr", "create"]);
    assert_eq!(made.len(), 1);
    assert_eq!(
        made[0].argv,
        [
            "pr",
            "create",
            "--repo",
            "octo/cat",
            "--head",
            "feature/x",
            "--base",
            "main",
            "--title",
            "Add x",
            "--body-file",
            "-",
            "--draft"
        ]
    );
    assert_eq!(
        made[0].stdin,
        body.as_bytes(),
        "the description, byte for byte"
    );
    assert!(!made[0].tty);
    // Remembered, and reloaded at once though the last load was just now.
    tokio::time::timeout(TIMEOUT, async {
        while memory.0.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the base is remembered");
    assert_eq!(
        memory
            .0
            .lock()
            .unwrap()
            .get("feature/x")
            .map(String::as_str),
        Some("main"),
        "remembered for its branch"
    );
    tokio::time::timeout(TIMEOUT, s.h.m.wait_prs_loads(s.id, loads))
        .await
        .expect("reloaded at once");
    assert!(
        s.labels()
            .await
            .iter()
            .any(|l| l.name == "feature/x" && l.pr.as_ref().map(|p| p.number) == Some(42))
    );
    // The next suggestion offers the base used.
    s.gh.reply(
        "repo-view",
        0,
        r#"{"defaultBranchRef":{"name":"other"}}"#,
        "",
    );
    assert_eq!(
        s.h.m.pr_suggest(s.id, "feature/x").await.unwrap().base,
        "main"
    );

    // Up to date with its namesake: not pushed again; ready, not a draft.
    let pushes =
        s.h.log
            .since(0)
            .iter()
            .filter(|r| r.args.first().map(String::as_str) == Some("push"))
            .count();
    s.gh.reply("pr-create", 0, "https://github.com/octo/cat/pull/43\n", "");
    let out =
        s.h.run(s.id, create("feature/x", "main", "Again", "", false))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert!(
        out.message.starts_with("Pull request #43 opened"),
        "{}",
        out.message
    );
    let after =
        s.h.log
            .since(0)
            .iter()
            .filter(|r| r.args.first().map(String::as_str) == Some("push"))
            .count();
    assert_eq!(after, pushes, "nothing to push");
    assert!(
        !s.gh.calls_of(&["pr", "create"])[1]
            .argv
            .contains(&"--draft".to_owned())
    );
}

/// `gh` says one exists already: done, with an `open_url` hint to it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_existing_pull_request_is_offered_to_open() {
    let s = setup().await;
    s.repo.branch("feature");
    s.repo.git(&["push", "-q", "-u", "origin", "feature"]);
    s.gh.reply(
        "pr-create",
        1,
        "",
        "a pull request for branch \"feature\" into branch \"main\" already exists:\nhttps://github.com/octo/cat/pull/7\n",
    );
    let out =
        s.h.run(s.id, create("feature", "main", "T", "b", false))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.message,
        "Pull request #7 is open already. feature into main."
    );
    assert_eq!(
        out.hints,
        [OpHint::OpenUrl {
            url: "https://github.com/octo/cat/pull/7".into(),
            label: "Open pull request".into()
        }]
    );
}

/// Unavailable (no gh, signed out): failed with the plain reason and, the branch pushed,
/// the compare page to open instead; a rejected push fails with the push's hints, and gh
/// is not run.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_gh_the_compare_page_is_offered_and_a_rejected_push_stops_it() {
    let s = setup().await;
    s.repo.branch("feature");
    let empty = tempfile::tempdir().unwrap();
    s.h.m
        .set_tool_path(Some(empty.path().as_os_str().to_owned()));
    let out =
        s.h.run(s.id, create("feature", "main", "T", "b", false))
            .await;
    // Without gh: pushed all the same, and done: finished on GitHub.
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.message,
        "Pushed feature to origin. Finish the pull request on GitHub."
    );
    assert_eq!(
        out.hints,
        [OpHint::OpenUrl {
            // The form's title and description go with it.
            url: "https://github.com/octo/cat/compare/main...feature?expand=1&title=T&body=b"
                .into(),
            label: "Open the compare page".into()
        }]
    );
    assert!(
        s.repo
            .git_succeeds(&["rev-parse", "--verify", "refs/remotes/origin/feature"]),
        "pushed, so the compare page shows it"
    );
    // Nothing more to push: said so.
    let out =
        s.h.run(s.id, create("feature", "main", "T", "b", false))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.message,
        "feature is on origin already. Finish the pull request on GitHub."
    );

    // Signed out: as without gh, done, finished on the compare page.
    s.h.m.set_tool_path(Some(s.gh.path()));
    s.gh.reply(
        "pr-create",
        4,
        "",
        "To get started with GitHub CLI, please run:  gh auth login\n",
    );
    s.repo.git(&["switch", "-q", "feature"]);
    s.repo.commit("one more");
    s.repo.git(&["switch", "-q", "main"]);
    let out =
        s.h.run(s.id, create("feature", "main", "T", "b", false))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.message,
        "Pushed feature to origin. Finish the pull request on GitHub."
    );
    assert!(matches!(&out.hints[..], [OpHint::OpenUrl { url, .. }] if url.contains("/compare/")));
    assert_eq!(s.gh.calls_of(&["pr", "create"]).len(), 1);
    // Once the list says signed out, gh is not asked to create at all.
    s.gh.reply(
        "pr-list",
        4,
        "",
        "To get started with GitHub CLI, please run:  gh auth login\n",
    );
    s.h.m.set_prs_every(Duration::ZERO);
    let snap = s.load().await;
    assert_eq!(snap.prs.reason, Some(PrUnavailable::SignedOut));
    let out =
        s.h.run(s.id, create("feature", "main", "T", "b", false))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.message,
        "feature is on origin already. Finish the pull request on GitHub."
    );
    assert_eq!(s.gh.calls_of(&["pr", "create"]).len(), 1, "not asked again");

    // The remote has moved on: the push is rejected, nothing is made.
    let other = TestRepo::clone_of(&s._origin);
    other.git(&["switch", "-q", "feature"]);
    other.commit("theirs");
    other.git(&["push", "-q", "origin", "feature"]);
    s.repo.git(&["switch", "-q", "feature"]);
    s.repo.commit("mine");
    s.repo.git(&["fetch", "-q", "origin"]);
    let made = s.gh.calls_of(&["pr", "create"]).len();
    let out =
        s.h.run(s.id, create("feature", "main", "T", "b", false))
            .await;
    assert_eq!(out.status, OpStatus::Failed, "{out:#?}");
    assert!(out.hints.contains(&OpHint::Fetch), "{:?}", out.hints);
    assert_eq!(s.gh.calls_of(&["pr", "create"]).len(), made, "gh not run");
}

/// Bad requests are refused before anything runs: an empty or multi-line title, a base
/// that is option-like or not on the remote.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bad_pull_request_requests_are_refused_before_anything_runs() {
    let s = setup().await;
    s.repo.branch("feature");
    for request in [
        create("feature", "main", "  ", "b", false),
        create("feature", "main", "two\nlines", "b", false),
        create("feature", "-x", "T", "b", false),
        create("-f", "main", "T", "b", false),
    ] {
        let err = s.h.m.run_op(s.id, request, &[]).await.unwrap_err();
        assert!(
            matches!(
                err.code,
                gg_core::error::ErrorCode::BadRequest | gg_core::error::ErrorCode::BadName
            ),
            "{err:?}"
        );
    }
    let mark = s.h.last_log_id();
    let out =
        s.h.run(s.id, create("feature", "nowhere", "T", "b", false))
            .await;
    assert_eq!(out.status, OpStatus::Failed);
    assert_eq!(
        out.message,
        "Nothing was opened. nowhere is not a branch on origin. Choose another base, or fetch first."
    );
    assert!(s.h.writes_since(mark).is_empty(), "nothing pushed");
    assert!(s.gh.calls().is_empty());
}

/// An Enterprise host `gh` has credentials stored for: `GH_HOST` names it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_enterprise_host_is_named_with_gh_host() {
    let s = setup_with("https://github.example.com/team/app.git").await;
    s.gh.reply("auth-token", 0, "", "");
    s.gh.reply("pr-list", 0, "[]", "");
    let snap = s.load().await;
    assert_eq!(snap.prs.status, PrStatus::Ready);
    let call = &s.gh.calls_of(&["pr", "list"])[0];
    assert!(
        call.env.iter().any(|e| e == "GH_HOST=github.example.com"),
        "{:?}",
        call.env
    );
}

/// Security: `gh` runs `git` itself in the repository. Its git gets the protection the app's
/// own git children have, through the environment git honours in every child: no prompt,
/// editor or pager, no optional locks, none of an enclosing git's repository variables, and
/// the app's settings as command-line config (`core.fsmonitor=false`, …) plus no hooks.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_git_gh_runs_is_protected_as_the_apps_own() {
    let s = setup().await;
    s.repo
        .git(&["config", "core.fsmonitor", "touch fsmonitor-ran"]);
    s.repo.git(&["config", "core.hooksPath", ".githooks"]);
    s.gh.reply("pr-list", 0, "[]", "");
    s.gh.run_on(
        "pr-list",
        "git config --get core.fsmonitor; git config --get core.hooksPath; git status --short >/dev/null",
    );
    s.load().await;
    let call = &s.gh.calls_of(&["pr", "list"])[0];
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let git_env: Vec<&String> = call.env.iter().filter(|e| e.starts_with("GIT_")).collect();
    assert_eq!(call.ran, format!("false\n{null}\n"), "{git_env:?}");
    assert!(!s.repo.path().join("fsmonitor-ran").exists());
    for set in [
        "GIT_TERMINAL_PROMPT=0",
        "GIT_OPTIONAL_LOCKS=0",
        "GIT_EDITOR=true",
        "GIT_SEQUENCE_EDITOR=true",
        "GIT_MERGE_AUTOEDIT=no",
        "GIT_PAGER=cat",
    ] {
        assert!(call.env.iter().any(|e| e == set), "{set}: {git_env:?}");
    }
    // The app's settings as command-line config, after anything inherited (minor 1).
    let params = format!(
        "GIT_CONFIG_PARAMETERS='core.quotePath=false' 'color.ui=false' \
         'log.showSignature=false' 'core.fsmonitor=false' 'core.hooksPath={null}'"
    );
    assert!(call.env.contains(&params), "{git_env:?}");
    // None of its own: the count is the one this test was started with (none, usually).
    let count_here = std::env::var("GIT_CONFIG_COUNT")
        .ok()
        .map(|n| format!("GIT_CONFIG_COUNT={n}"));
    let count_there = call
        .env
        .iter()
        .find(|e| e.starts_with("GIT_CONFIG_COUNT="))
        .cloned();
    assert_eq!(count_there, count_here);
    for var in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
    ] {
        assert!(
            !call.env.iter().any(|e| e.starts_with(&format!("{var}="))),
            "{var}: {git_env:?}"
        );
    }
}

/// One choice of repository: every `gh` command names the repository the
/// app chose (`--repo`), never left to `gh`. In a fork workflow, remotes `fork` (ada's, the
/// branch's upstream) and `main-repo` (octo's), with the base on `main-repo`: the pull
/// request goes to octo/cat from `ada:topic`; when `gh` cannot make it, the compare page is
/// main-repo's, comparing ada's branch.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fork_workflow_names_the_base_repository_and_the_forks_branch() {
    let s = setup().await;
    s.repo.git(&["remote", "rename", "origin", "main-repo"]);
    let fork = s.repo.clone_as_remote_named("fork");
    s.repo
        .git(&["remote", "set-url", "fork", "git@github.com:ada/cat.git"]);
    behind(&s.repo, "git@github.com:ada/cat.git", &fork);
    s.repo.branch("topic");
    s.repo.git(&["push", "-q", "-u", "fork", "topic"]);
    s.gh.reply("pr-list", 0, "[]", "");
    s.load().await;
    let suggested = s.h.m.pr_suggest(s.id, "topic").await.unwrap();
    assert_eq!(
        suggested.base_remote.as_deref(),
        Some("fork"),
        "no upstream/github/origin: the first remote, as for the list"
    );

    s.gh.reply("pr-create", 0, "https://github.com/octo/cat/pull/5\n", "");
    let mut request = create("topic", "main", "Topic", "", false);
    if let OpRequest::PrCreate { base_remote, .. } = &mut request {
        *base_remote = Some("main-repo".into());
    }
    let out = s.h.run(s.id, request.clone()).await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    let made = &s.gh.calls_of(&["pr", "create"])[0];
    assert_eq!(
        made.argv[..8],
        [
            "pr",
            "create",
            "--repo",
            "octo/cat",
            "--head",
            "ada:topic",
            "--base",
            "main"
        ]
    );

    // gh cannot make it: said as such, with the compare page of the base repository and
    // the fork's branch.
    s.gh.reply("pr-create", 1, "", "HTTP 502: bad gateway\n");
    let out = s.h.run(s.id, request).await;
    assert_eq!(out.status, OpStatus::Failed, "{out:#?}");
    assert_eq!(
        out.message,
        "gh could not open the pull request. HTTP 502: bad gateway."
    );
    assert_eq!(
        out.hints,
        [OpHint::OpenUrl {
            url: "https://github.com/octo/cat/compare/main...ada:topic?expand=1&title=Topic".into(),
            label: "Open the compare page".into()
        }]
    );

    // A remote that is not one: refused, nothing run.
    let before = s.gh.calls().len();
    let mut bad = create("topic", "main", "Topic", "", false);
    if let OpRequest::PrCreate { base_remote, .. } = &mut bad {
        *base_remote = Some("nope".into());
    }
    let out = s.h.run(s.id, bad).await;
    assert_eq!(out.status, OpStatus::Failed);
    assert_eq!(s.gh.calls().len(), before);

    // gh never ran without naming the repository.
    for call in s.gh.calls() {
        let named = call.argv.iter().any(|a| a == "--repo")
            || call.argv[..2] == ["repo", "view"] && call.argv.len() > 2;
        assert!(named, "{:?}", call.argv);
        assert!(!call.env.iter().any(|e| e.starts_with("GH_REPO=")));
        assert!(!call.env.iter().any(|e| e.starts_with("GH_HOST=")));
    }
}

/// The suggestion says where `pr_create` will push and whether it must,
/// worked out by the same code: `remote.pushDefault=fork` sends the branch to the fork
/// (not the base repository's remote); a namesake there that is behind needs a push; one
/// that is up to date does not. It also names the base repository.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_suggestion_says_where_the_branch_is_pushed_and_whether_it_must_be() {
    let s = setup().await;
    let fork = s.repo.clone_as_remote_named("fork");
    s.repo
        .git(&["remote", "set-url", "fork", "git@github.com:ada/cat.git"]);
    behind(&s.repo, "git@github.com:ada/cat.git", &fork);
    s.repo.git(&["config", "remote.pushDefault", "fork"]);
    s.repo.branch("topic");
    s.gh.reply("pr-list", 0, "[]", "");
    s.load().await;

    let suggested = s.h.m.pr_suggest(s.id, "topic").await.unwrap();
    assert_eq!(suggested.base_remote.as_deref(), Some("origin"));
    assert_eq!(suggested.repo.as_deref(), Some("octo/cat"));
    assert_eq!(suggested.push_remote.as_deref(), Some("fork"));
    assert_eq!(suggested.push_to.as_deref(), Some("fork/topic"));
    assert!(suggested.needs_push, "not on the fork yet");

    // On the fork and up to date: no push.
    s.repo.git(&["push", "-q", "fork", "topic"]);
    let suggested = s.h.m.pr_suggest(s.id, "topic").await.unwrap();
    assert!(!suggested.needs_push);
    // Behind there (a new commit here): a push.
    s.repo.git(&["switch", "-q", "topic"]);
    s.repo.commit("more");
    let suggested = s.h.m.pr_suggest(s.id, "topic").await.unwrap();
    assert!(suggested.needs_push);

    // pr_create pushes exactly there.
    s.gh.reply("pr-create", 0, "https://github.com/octo/cat/pull/9\n", "");
    let mark = s.h.last_log_id();
    let out =
        s.h.run(s.id, create("topic", "main", "Topic", "", false))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    let pushes: Vec<Vec<String>> =
        s.h.writes_since(mark)
            .into_iter()
            .filter(|r| r.args.first().map(String::as_str) == Some("push"))
            .map(|r| r.args)
            .collect();
    assert_eq!(pushes.len(), 1, "{pushes:?}");
    assert!(pushes[0].iter().any(|a| a == "fork"), "{pushes:?}");
    let made = &s.gh.calls_of(&["pr", "create"])[0];
    assert!(
        made.argv.iter().any(|a| a == "ada:topic"),
        "{:?}",
        made.argv
    );
}

/// ssh aliases: `git@github.com-work:me/r.git` and `git@gh-work:me/r.git`
/// stand for github.com in the user's ssh config; the real host is asked of `ssh -G` (once
/// per alias per run), and the GitHub check, `--repo` and the compare page use it. When ssh
/// cannot tell, the host as written is kept (not GitHub, no credentials stored for it).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ssh_aliases_are_resolved_to_the_real_host() {
    for alias in ["github.com-work", "gh-work"] {
        let url = format!("git@{alias}:me/cat.git");
        let s = setup_with(&url).await;
        s.gh.ssh_alias(alias, "github.com");
        s.gh.reply("pr-list", 0, "[]", "");
        s.h.m.set_prs_every(Duration::ZERO);
        let snap = s.load().await;
        assert_eq!(snap.prs.status, PrStatus::Ready, "{alias}: {:?}", snap.prs);
        let listed = &s.gh.calls_of(&["pr", "list"])[0];
        assert_eq!(listed.argv[2..4], ["--repo", "me/cat"], "{alias}");
        assert!(
            !listed.env.iter().any(|e| e.starts_with("GH_HOST=")),
            "{alias}"
        );
        assert!(
            s.gh.calls_of(&["auth", "token"]).is_empty(),
            "{alias}: GitHub by name"
        );
        let suggested = s.h.m.pr_suggest(s.id, "main").await.unwrap();
        assert_eq!(
            suggested.compare_url.as_deref(),
            Some("https://github.com/me/cat/compare/main...main?expand=1"),
            "{alias}"
        );
        s.load().await;
        assert_eq!(
            s.gh.ssh_calls(),
            [["-G", "--", alias]],
            "{alias}: asked once for the run of the app"
        );
    }

    // ssh cannot tell: the host as written, which gh has no credentials for.
    let s = setup_with("git@gh-other:me/cat.git").await;
    s.gh.ssh_fails(Some(255));
    s.gh.reply("auth-token", 1, "", "");
    let snap = s.load().await;
    assert_eq!(snap.prs.reason, Some(PrUnavailable::NotGithub));
    assert_eq!(
        s.gh.calls_of(&["auth", "token"])[0].argv,
        ["auth", "token", "--hostname", "gh-other"]
    );
}

/// A test build never runs the real `gh` or `ssh`: only those in the first folder of a tool
/// `PATH` that was set.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_test_build_runs_only_the_fake_tools() {
    let s = setup_with("git@gh-work:me/cat.git").await;
    s.gh.ssh_alias("gh-work", "github.com");
    let empty = tempfile::tempdir().unwrap();
    let mut path = empty.path().as_os_str().to_owned();
    path.push(":");
    path.push(s.gh.path());
    s.h.m.set_tool_path(Some(path));
    s.h.m.set_prs_every(Duration::ZERO);
    let snap = s.load().await;
    assert!(s.gh.calls().is_empty() && s.gh.ssh_calls().is_empty());
    assert_eq!(snap.prs.status, PrStatus::Unavailable);
    s.h.m.set_tool_path(None);
    let snap = s.load().await;
    assert!(s.gh.calls().is_empty() && s.gh.ssh_calls().is_empty());
    assert_eq!(snap.prs.status, PrStatus::Unavailable);
}

/// `gh pr create` made it but printed no address the app takes: done, said
/// so, the list reloaded at once. An address on the host with another port is taken.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pull_request_made_without_an_address_printed_is_done() {
    let s = setup().await;
    s.gh.reply("pr-list", 0, "[]", "");
    s.load().await;
    s.repo.branch("feature");
    s.repo.git(&["push", "-q", "-u", "origin", "feature"]);
    s.gh.reply("pr-create", 0, "Creating pull request...\n", "");
    let loads = s.h.m.prs_loads(s.id);
    let out =
        s.h.run(s.id, create("feature", "main", "T", "", false))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(
        out.message,
        "Pull request opened. feature into main, gh did not print its address."
    );
    tokio::time::timeout(TIMEOUT, s.h.m.wait_prs_loads(s.id, loads))
        .await
        .expect("reloaded at once");

    s.gh.reply(
        "pr-create",
        0,
        "https://github.com:443/octo/cat/pull/8\n",
        "",
    );
    let out =
        s.h.run(s.id, create("feature", "main", "T", "", false))
            .await;
    assert_eq!(out.status, OpStatus::Done, "{out:#?}");
    assert_eq!(out.message, "Pull request #8 opened. feature into main.");
    assert!(
        matches!(&out.hints[..], [OpHint::OpenUrl { url, .. }] if url == "https://github.com:443/octo/cat/pull/8"),
        "{:?}",
        out.hints
    );
}

/// Security: ssh puts the host into `Match exec` and `ProxyCommand` strings of the user's
/// ssh config (`%h`, `%n`), which a shell runs; `ssh -G` is run only for a plain host name
/// (letters, digits, `.`, `_`, `-`; no leading or trailing dot or hyphen; at most 253), any
/// other host is kept as written (and is not GitHub).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ssh_is_never_asked_about_a_host_that_is_not_a_plain_name() {
    for host in [
        "$(touch x)",
        "a`id`b",
        "a;b",
        "%h",
        "a'b",
        "a\"b",
        ".lead",
        "trail-",
        "a|b",
    ] {
        let s = setup_with(&format!("git@{host}:me/cat.git")).await;
        s.gh.reply("auth-token", 1, "", "");
        let snap = s.load().await;
        assert_eq!(snap.prs.reason, Some(PrUnavailable::NotGithub), "{host}");
        assert!(s.gh.ssh_calls().is_empty(), "{host}: ssh was run");
    }
    // ssh's answer is taken only when it is a plain name too.
    let s = setup_with("git@gh-work:me/cat.git").await;
    s.gh.ssh_alias("gh-work", "github.com;id");
    s.gh.reply("auth-token", 1, "", "");
    let snap = s.load().await;
    assert_eq!(snap.prs.reason, Some(PrUnavailable::NotGithub));
    assert_eq!(s.gh.ssh_calls().len(), 1);
}

/// Security: a remote whose host is not a plain name is not on GitHub,
/// whatever it ends with (`x?.ghe.com` passes a suffix test, but git and gh read `x`):
/// neither the fake `gh` nor the fake `ssh` is ever run for it, not even to ask for stored
/// credentials.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_host_that_only_ends_like_github_never_runs_gh_or_ssh() {
    for url in [
        "git@evil.example?.ghe.com:o/n.git",
        "git@evil.example#.ghe.com:o/n.git",
        "git@a b.ghe.com:o/n.git",
        "git@x%2e.ghe.com:o/n.git",
        "ssh://git@x%2e.ghe.com/o/n.git",
    ] {
        let s = setup_with(url).await;
        let snap = s.load().await;
        assert_eq!(snap.prs.reason, Some(PrUnavailable::NotGithub), "{url}");
        let suggested = s.h.m.pr_suggest(s.id, "main").await.unwrap();
        assert_eq!(suggested.compare_url, None, "{url}");
        assert!(s.gh.calls().is_empty(), "{url}: gh was run");
        assert!(s.gh.ssh_calls().is_empty(), "{url}: ssh was run");
    }
    // Upper case and a trailing dot: the same Enterprise Cloud host.
    let s = setup_with("git@ACME.GHE.COM.:octo/cat.git").await;
    s.gh.reply("pr-list", 0, "[]", "");
    let snap = s.load().await;
    assert_eq!(snap.prs.status, PrStatus::Ready, "{snap:?}");
    let list = s.gh.calls_of(&["pr", "list"]);
    assert!(
        list[0].env.iter().any(|e| e == "GH_HOST=acme.ghe.com"),
        "{:?}",
        list[0].env
    );
}

/// A "no" is not kept for the whole run: no credentials stored for a
/// host, and an `ssh -G` that failed, are asked again when the user refreshes (after `gh
/// auth login`, or a fixed ssh config); a "yes" is kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_no_is_asked_again_when_the_user_refreshes() {
    let s = setup_with("https://github.example.com/team/app.git").await;
    s.h.m.set_prs_every(Duration::ZERO);
    s.gh.reply("auth-token", 1, "", "");
    let snap = s.load().await;
    assert_eq!(snap.prs.reason, Some(PrUnavailable::NotGithub));
    s.gh.reply("auth-token", 0, "", "");
    s.gh.reply("pr-list", 0, "[]", "");
    let snap = s.load().await;
    assert_eq!(snap.prs.status, PrStatus::Ready, "{:?}", snap.prs);
    s.load().await;
    assert_eq!(s.gh.calls_of(&["auth", "token"]).len(), 2, "a yes is kept");

    let s = setup_with("git@gh-other:me/cat.git").await;
    s.h.m.set_prs_every(Duration::ZERO);
    s.gh.ssh_fails(Some(255));
    s.gh.reply("auth-token", 1, "", "");
    let snap = s.load().await;
    assert_eq!(snap.prs.reason, Some(PrUnavailable::NotGithub));
    s.gh.ssh_fails(None);
    s.gh.ssh_alias("gh-other", "github.com");
    s.gh.reply("pr-list", 0, "[]", "");
    let snap = s.load().await;
    assert_eq!(snap.prs.status, PrStatus::Ready, "{:?}", snap.prs);
    assert_eq!(s.gh.ssh_calls().len(), 2);
}

/// An Enterprise host while `gh` is not installed cannot be checked
/// for credentials: the reason is that gh is missing, not that the remote is not GitHub.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_enterprise_host_without_gh_says_gh_is_missing() {
    let s = setup_with("https://github.example.com/team/app.git").await;
    let empty = tempfile::tempdir().unwrap();
    s.h.m
        .set_tool_path(Some(empty.path().as_os_str().to_owned()));
    let snap = s.load().await;
    assert_eq!(snap.prs.reason, Some(PrUnavailable::NoGh), "{:?}", snap.prs);
}

/// No flicker: a repository known not to be on GitHub, or without `gh`, is
/// never shown as loading on its way to unavailable; one that can load is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn loading_is_shown_only_when_gh_will_be_asked() {
    let loading = |s: &Setup| {
        s.h.sink
            .events()
            .into_iter()
            .filter(|(n, v)| n == "repo-changed" && v["prs"]["status"] == "loading")
            .count()
    };
    let s = setup_with("https://gitlab.com/octo/cat.git").await;
    s.gh.reply("auth-token", 1, "", "");
    s.h.m.set_prs_every(Duration::ZERO);
    s.load().await;
    s.load().await;
    assert_eq!(loading(&s), 0, "not GitHub");

    let s = setup().await;
    let empty = tempfile::tempdir().unwrap();
    s.h.m
        .set_tool_path(Some(empty.path().as_os_str().to_owned()));
    s.h.m.set_prs_every(Duration::ZERO);
    s.load().await;
    s.load().await;
    assert_eq!(loading(&s), 0, "no gh");

    let s = setup().await;
    s.gh.reply("pr-list", 0, "[]", "");
    s.load().await;
    assert_eq!(loading(&s), 1, "gh asked");
}

/// Without the remote's HEAD, the default branch is main (the remote has it) until gh says
/// otherwise: on main nothing is compared by history (the suggestion asks gh, which names
/// trunk, the base); what gh said is then kept, never asked again for it: trunk is the default
/// branch, with no Committed on branch, and main is compared with trunk.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh_s_default_branch_as_last_said_tells_the_default_branch() {
    let s = setup().await;
    s.repo.git(&["switch", "-q", "-c", "trunk"]);
    s.repo.commit("trunk's own");
    s.repo.git(&["push", "-q", "-u", "origin", "trunk"]);
    s.repo.git(&["switch", "-q", "main"]);
    s.repo.commit("main's own");
    s.repo.git(&["push", "-q", "origin", "main"]);
    s.repo.git(&["switch", "-q", "trunk"]);
    // As a repository pushed, never cloned, has it (the setup's fetch made one).
    s.repo.git(&["remote", "set-head", "origin", "-d"]);
    s.h.m.refresh(s.id).await.unwrap();
    tokio::time::timeout(TIMEOUT, s.h.m.wait_loaded(s.id))
        .await
        .unwrap();
    assert!(
        s.repo
            .git(&["for-each-ref", "refs/remotes/origin/HEAD"])
            .is_empty()
    );
    let wt = s.repo.path();
    // trunk, made from main: compared with it.
    assert_eq!(
        s.h.m.branch_files(s.id, wt).await.unwrap().map(|f| f.base),
        Some("origin/main".into())
    );
    assert!(s.gh.calls_of(&["repo", "view"]).is_empty());
    // main: the default branch, so gh is asked (step 5), and names trunk.
    s.gh.reply(
        "repo-view",
        0,
        r#"{"defaultBranchRef":{"name":"trunk"}}"#,
        "",
    );
    assert_eq!(s.h.m.pr_suggest(s.id, "main").await.unwrap().base, "trunk");
    assert_eq!(s.gh.calls_of(&["repo", "view"]).len(), 1);
    // Kept: trunk is the default branch now, nothing to compare it with.
    assert_eq!(s.h.m.branch_files(s.id, wt).await.unwrap(), None);
    // And main goes into trunk, by history.
    assert_eq!(
        s.h.m
            .branch_base_for_tests(s.id, "main", "origin")
            .await
            .unwrap(),
        ("trunk".into(), Some("nearest"))
    );
    assert_eq!(
        s.gh.calls_of(&["repo", "view"]).len(),
        1,
        "never asked for this"
    );
}

/// `pr_suggest` asks gh for the default branch and for the branch's pull request at once,
/// under one time limit: two slow answers take the time of one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_suggestion_asks_gh_both_questions_at_once() {
    let s = setup().await;
    s.repo.branch("feature");
    s.gh.reply(
        "repo-view",
        0,
        r#"{"defaultBranchRef":{"name":"main"}}"#,
        "",
    );
    s.gh.reply(
        "pr-list-head",
        0,
        &list(&[pr(3, "feature", "octo", false, false)]),
        "",
    );
    s.gh.slow("repo-view", 1);
    s.gh.slow("pr-list-head", 1);
    let suggested = s.h.m.pr_suggest(s.id, "feature").await.unwrap();
    assert_eq!(suggested.base, "main");
    assert_eq!(suggested.existing.map(|p| p.number), Some(3));
    // Each started before the other had answered (by the fake's own
    // record, not the wall clock of a loaded machine).
    let view = &s.gh.calls_of(&["repo", "view"])[0];
    let list = &s
        .gh
        .calls_of(&["pr", "list", "--repo", "octo/cat", "--head"])[0];
    let (a, b) = (view, list);
    assert!(
        a.started.unwrap() < b.done.unwrap() && b.started.unwrap() < a.done.unwrap(),
        "one after the other: {a:?} {b:?}"
    );
}

/// The browser opens only the repository's GitHub web host (as
/// the pull requests resolve it) or github.com, never another site a future UI path might
/// turn repository text into.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_repositorys_github_host_opens_in_the_browser() {
    use gg_core::launch::{External, Programs};
    let s = setup_with("https://ghe.example.ghe.com/octo/cat.git").await;
    s.h.m.record_launches();
    let programs = Programs {
        editor: None,
        terminal: None,
    };
    for url in [
        "https://ghe.example.ghe.com/octo/cat/pull/3",
        "https://github.com/octo/cat/pull/3",
    ] {
        s.h.m
            .open_external(s.id, External::Url, None, Some(url), programs)
            .await
            .unwrap_or_else(|e| panic!("{url}: {e:?}"));
    }
    for url in [
        "https://evil.example.com/phish",
        "https://github.com.evil.example/x",
        "https://ghe.example.ghe.com:8443/octo/cat",
    ] {
        let err =
            s.h.m
                .open_external(s.id, External::Url, None, Some(url), programs)
                .await
                .expect_err(url);
        assert_eq!(err.code, gg_core::error::ErrorCode::BadRequest, "{url}");
        assert!(err.message.starts_with("Not opened:"), "{}", err.message);
    }
    assert_eq!(s.h.m.launches().len(), 2);
}
