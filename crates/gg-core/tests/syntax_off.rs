//! "Syntax colours in diffs" off: no colouring work at all (no ticket, nothing started, the
//! definitions never read); on again, through dispatch, the colours come under the diff's
//! ticket. A test binary of its own: nothing else here colours anything.

use std::sync::Arc;
use std::time::Duration;

use gg_core::Core;
use gg_core::testutil::{RecordingSink, TestRepo};
use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(20);

async fn call(core: &Arc<Core>, cmd: &str, args: Value) -> Value {
    tokio::time::timeout(TIMEOUT, core.dispatch(cmd, args))
        .await
        .expect("answers")
        .unwrap_or_else(|e| panic!("{cmd} failed: {e:?}"))
}

#[tokio::test]
async fn off_does_no_work_and_on_colours_through_dispatch() {
    let repo = TestRepo::new();
    repo.write("a.rs", "fn a() {}\n");
    repo.commit_all("base");
    repo.write("a.rs", "// note\nfn a() {}\n");
    let config = tempfile::tempdir().unwrap();
    let sink = Arc::new(RecordingSink::default());
    let core = Core::new(config.path().to_path_buf(), None, sink.clone())
        .await
        .expect("core starts");
    let settings = call(
        &core,
        "update_settings",
        json!({ "patch": { "diffSyntax": false } }),
    )
    .await;
    assert_eq!(settings["diffSyntax"], false);
    let snap = call(&core, "open_repo", json!({ "path": repo.path() })).await;
    let id = snap["repoId"].clone();
    let args = json!({
        "repoId": id,
        "view": "diff-1",
        "source": { "kind": "worktree", "worktree": repo.path() },
        "path": "a.rs",
    });
    let d = call(&core, "file_diff", args.clone()).await;
    assert_eq!(d["body"]["kind"], "text");
    assert!(d.get("syntax").is_none(), "{d}");
    let p = call(
        &core,
        "patch_diff",
        json!({ "path": "a.rs", "status": "M", "patch": "@@ -1 +1 @@\n-a\n+b\n", "linesChanged": true, "view": "diff-inbox" }),
    )
    .await;
    assert!(p.get("syntax").is_none(), "{p}");
    assert_eq!(gg_core::syntax::worker::started(), 0, "nothing started");
    assert!(
        !gg_core::syntax::is_loaded(),
        "the definitions are not even read"
    );

    call(
        &core,
        "update_settings",
        json!({ "patch": { "diffSyntax": true } }),
    )
    .await;
    let d = call(&core, "file_diff", args).await;
    let ticket = d["syntax"].as_u64().expect("a ticket");
    let answer = call(&core, "diff_syntax", json!({ "ticket": ticket })).await;
    assert_eq!(answer["done"], true);
    let colours = answer["lines"].as_array().expect("colours");
    assert_eq!(colours.len(), 2);
    assert!(colours[0].as_str().unwrap().starts_with('b'), "{colours:?}");
    // A ticket asked for twice, or never given: nothing.
    assert_eq!(
        call(&core, "diff_syntax", json!({ "ticket": ticket })).await,
        Value::Null
    );
    assert_eq!(
        call(&core, "diff_syntax", json!({ "ticket": 999_999 })).await,
        Value::Null
    );
    // A pull request's file, its hunks alone.
    let p = call(
        &core,
        "patch_diff",
        json!({ "path": "a.rs", "status": "M", "patch": "@@ -1 +1 @@\n-fn a() {}\n+// b\n", "linesChanged": true, "view": "diff-inbox" }),
    )
    .await;
    let ticket = p["syntax"].as_u64().expect("a ticket");
    let colours = call(&core, "diff_syntax", json!({ "ticket": ticket })).await;
    assert_eq!(colours["lines"][1], "b4");
}
