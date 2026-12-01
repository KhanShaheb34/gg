//! Making a GitHub repository for a local repository that has no remote ("Publish to GitHub"),
//! pure parts (the work is `ops/publish.rs`, an operation, and `repo/publish.rs`, the accounts
//! offered):
//!
//! - GitHub's rules for a repository's name ([`check_name`]) and the name offered for a folder
//!   ([`suggest_name`]); an owner and a description as gg hands them to `gh`.
//! - `gh`'s arguments ([`create_args`]): `repo create <owner>/<name> --private|--public
//!   [--description=<text>] --source=. --remote origin`, run in the main worktree: `gh` makes
//!   the repository and adds it as `origin` (its address by the protocol `gh` is set to use).
//!   It never pushes: gg's own push follows, as Publish does.
//! - The accounts a repository can be made under ([`OWNERS_QUERY`], [`parse_owners`]): the
//!   signed-in account, and the organisations GitHub says it can create repositories in.
//! - What a failure of `gh repo create` says ([`create_failure`]), and which field of the form
//!   it is about.
//!
//! The user's text never reaches a shell: everything is one argument of an argument array,
//! the description after `=` (never read as an option).

use serde::Serialize;
use serde_json::Value;

use crate::dto::{InboxProblem, InputField};
use crate::gh::GhFailure;
use crate::hosts::is_plain_word;
use crate::inbox::problem_of_text;
use crate::notice::said;

/// Most characters of a repository's name on GitHub.
pub const MAX_NAME: usize = 100;
/// Most characters of a description gg sends (GitHub's own limit is about this).
pub const MAX_DESCRIPTION: usize = 350;
/// The remote the new repository is added as.
pub const REMOTE: &str = "origin";

/// What GitHub takes in a name, said once for every refusal.
const TAKES: &str = "GitHub takes letters, digits, ., - and _";

/// Why `name` cannot be a repository's name on GitHub, in one sentence; `Ok` when it can:
/// 1 to 100 of `A-Z a-z 0-9 . - _`, not `.` or `..`, not starting with `-` (never read as an
/// option), not ending in `.git` (GitHub would take that off).
pub fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Name the repository.".to_owned());
    }
    if let Some(c) = name
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
    {
        let what = if c == ' ' {
            "a space".to_owned()
        } else if c.is_control() {
            "a control character".to_owned()
        } else {
            format!("\u{201c}{c}\u{201d}")
        };
        return Err(format!("A name cannot have {what} in it: {TAKES}."));
    }
    if name.len() > MAX_NAME {
        return Err(format!(
            "A name is at most {MAX_NAME} characters; this one is {}.",
            name.len()
        ));
    }
    if name == "." || name == ".." {
        return Err(format!(
            "A repository cannot be named \u{201c}{name}\u{201d}."
        ));
    }
    if name.starts_with('-') {
        return Err("A name cannot start with -.".to_owned());
    }
    if name.to_ascii_lowercase().ends_with(".git") {
        return Err("A name cannot end in .git.".to_owned());
    }
    Ok(())
}

/// The name offered for a repository in folder `folder`: what GitHub would make of it, each
/// run of characters it does not take one `-`, without `-` at the ends or a `.git` at the end,
/// at most 100 characters. Empty when nothing is left that [`check_name`] takes.
pub fn suggest_name(folder: &str) -> String {
    let mut out = String::with_capacity(folder.len());
    for c in folder.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut name = out.as_str();
    loop {
        let before = name;
        name = name.trim_matches('-');
        if name.len() >= 4 && name[name.len() - 4..].eq_ignore_ascii_case(".git") {
            name = &name[..name.len() - 4];
        }
        if name == before {
            break;
        }
    }
    let mut name = name.to_owned();
    name.truncate(MAX_NAME);
    let name = name.trim_end_matches('-');
    if check_name(name).is_ok() {
        name.to_owned()
    } else {
        String::new()
    }
}

/// Whether `owner` can be named to `gh` as an account or organisation: a login as GitHub
/// has them (letters, digits, `-`, and `_` for an enterprise's managed users), not starting
/// with `-`.
pub fn is_owner(owner: &str) -> bool {
    owner.len() <= 100
        && is_plain_word(owner)
        && owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// Why `text` cannot be a repository's description, if it cannot: one line, at most
/// [`MAX_DESCRIPTION`] characters.
pub fn check_description(text: &str) -> Result<(), String> {
    if text.chars().any(char::is_control) {
        return Err("A description is one line.".to_owned());
    }
    let n = text.chars().count();
    if n > MAX_DESCRIPTION {
        return Err(format!(
            "A description is at most {MAX_DESCRIPTION} characters; this one is {n}."
        ));
    }
    Ok(())
}

/// `gh`'s arguments for making `repo` (`owner/name`, or `host/owner/name` off github.com) from
/// the repository `gh` runs in: private or public, with `description` when it says anything,
/// added as remote `origin`. Nothing is pushed by `gh`.
pub fn create_args(repo: &str, private: bool, description: &str) -> Vec<String> {
    let mut args = vec![
        "repo".to_owned(),
        "create".to_owned(),
        repo.to_owned(),
        if private { "--private" } else { "--public" }.to_owned(),
    ];
    let description = description.trim();
    if !description.is_empty() {
        args.push(format!("--description={description}"));
    }
    args.extend([
        "--source=.".to_owned(),
        "--remote".to_owned(),
        REMOTE.to_owned(),
    ]);
    args
}

/// The accounts a repository can be made under (`gh api graphql`): the signed-in account and
/// the organisations it is a member of (the first 100), each with whether it may create
/// repositories there.
pub const OWNERS_QUERY: &str = "query GgOwners { viewer { login \
organizations(first: 100) { nodes { login viewerCanCreateRepositories } } } }";

/// The accounts of one GitHub host a repository can be made under, or why they could not be
/// read. Serialized camelCase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostOwners {
    pub host: String,
    /// The account `gh` is signed in as there.
    pub login: Option<String>,
    /// The organisations it can create repositories in, by name.
    pub orgs: Vec<String>,
    /// Why they could not be read (the Pull requests page's reasons); `None` when they were.
    pub problem: Option<InboxProblem>,
    /// What to say of the problem, in plain words.
    pub message: Option<String>,
    /// `gh`'s own words, on failure.
    pub detail: Option<String>,
}

impl HostOwners {
    /// A host whose accounts could not be read: `problem`, said as `message`, `gh`'s `detail`.
    pub fn failed(
        host: &str,
        problem: InboxProblem,
        message: String,
        detail: Option<String>,
    ) -> Self {
        Self {
            host: host.to_owned(),
            login: None,
            orgs: Vec::new(),
            problem: Some(problem),
            message: Some(message),
            detail: detail.filter(|d| !d.trim().is_empty()),
        }
    }
}

/// `gh`'s answer to [`OWNERS_QUERY`] on `host`: the login, and the organisations the viewer
/// can create repositories in (sorted by name; one whose name gg would not hand to `gh` left
/// out). `Err` with GitHub's message when the answer has no viewer.
pub fn parse_owners(stdout: &[u8], host: &str) -> Result<HostOwners, String> {
    let value: Value =
        serde_json::from_slice(stdout).map_err(|_| "gh's answer could not be read.".to_owned())?;
    let viewer = &value["data"]["viewer"];
    let Some(login) = viewer["login"].as_str().filter(|l| is_owner(l)) else {
        let message = value["errors"][0]["message"]
            .as_str()
            .unwrap_or("gh's answer names no account.");
        return Err(message.to_owned());
    };
    let mut orgs: Vec<String> = viewer["organizations"]["nodes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|o| o["viewerCanCreateRepositories"].as_bool() == Some(true))
        .filter_map(|o| o["login"].as_str())
        .filter(|o| is_owner(o) && !o.eq_ignore_ascii_case(login))
        .map(str::to_owned)
        .collect();
    orgs.sort_by_key(|o| o.to_ascii_lowercase());
    orgs.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    Ok(HostOwners {
        host: host.to_owned(),
        login: Some(login.to_owned()),
        orgs,
        problem: None,
        message: None,
        detail: None,
    })
}

/// The repository's page on `host` (`https://<host>/<owner>/<name>`).
pub fn page_of(host: &str, owner: &str, name: &str) -> String {
    format!("https://{host}/{owner}/{name}")
}

/// What `gh repo create` failing with `failure` says (a headline and the line under it, see
/// [`said`]), and the field of the form it is about: the name when GitHub has a repository of
/// that name already, the owner when the account may not create repositories there. Nothing
/// was made in any of these cases but those [`may_have_made`] tells (gh gave up waiting, or the
/// connection broke after the request went out), which say so.
pub(crate) fn create_failure(
    failure: &GhFailure,
    host: &str,
    owner: &str,
    name: &str,
) -> (String, Option<InputField>) {
    let repo = format!("{owner}/{name}");
    match failure {
        GhFailure::NoGh => (
            said(
                "The GitHub CLI (gh) was not found",
                "gg creates the repository through gh: install it from cli.github.com and sign \
                 in with gh auth login, then try again.",
            ),
            None,
        ),
        GhFailure::SignedOut(_) => (
            said(
                format!("gh is not signed in to {host}"),
                "Run gh auth login in a terminal, then try again.",
            ),
            None,
        ),
        GhFailure::Failed { message, detail } => {
            let text = format!("{message}\n{detail}");
            let lower = text.to_lowercase();
            if lower.contains("name already exists") || lower.contains("already exists on this") {
                return (
                    said(
                        format!("{repo} exists on GitHub already"),
                        "Choose another name.",
                    ),
                    Some(InputField::Name),
                );
            }
            if lower.contains("correct permissions")
                || lower.contains("not have permission")
                || lower.contains("resource not accessible")
                || lower.contains("http 403")
                || lower.contains("must have admin")
            {
                return (
                    said(
                        format!("You cannot create repositories in {owner}"),
                        format!(
                            "GitHub refused: an owner of {owner} can allow it, or choose another \
                             owner. Nothing was created."
                        ),
                    ),
                    Some(InputField::Owner),
                );
            }
            if lower.contains("could not resolve to a user")
                || lower.contains("could not find organization")
                || lower.contains("http 404")
            {
                return (
                    said(
                        format!("GitHub has no account named {owner}"),
                        "Choose another owner. Nothing was created.",
                    ),
                    Some(InputField::Owner),
                );
            }
            if may_have_made(failure) {
                let headline = if message.starts_with("gh did not answer within") {
                    "gh did not answer in time".to_owned()
                } else {
                    format!("{host} stopped answering")
                };
                return (
                    said(
                        headline,
                        format!(
                            "GitHub may have created {repo} all the same: look there before \
                             trying again."
                        ),
                    ),
                    None,
                );
            }
            match problem_of_text(&text) {
                Some(InboxProblem::Offline) => {
                    return (
                        said(
                            format!("{host} could not be reached"),
                            "Nothing was created. Check the connection, then try again.",
                        ),
                        None,
                    );
                }
                Some(InboxProblem::RateLimited) => {
                    return (
                        said(
                            format!("{host}'s rate limit was reached"),
                            "Nothing was created. Try again in a while.",
                        ),
                        None,
                    );
                }
                _ => {}
            }
            (
                said(
                    "gh could not create the repository",
                    crate::notice::capitalized(message.trim()),
                ),
                None,
            )
        }
    }
}

/// Whether `gh repo create` failing with `failure` may have made the repository all the same:
/// gh gave up waiting for GitHub, or the connection broke once the request could have reached
/// it (reset, a read that timed out, the answer cut short). A connection never made (no such
/// host, refused, no route: git's and Go's `dial tcp` errors) made nothing.
pub(crate) fn may_have_made(failure: &GhFailure) -> bool {
    let GhFailure::Failed { message, detail } = failure else {
        return false;
    };
    if message.starts_with("gh did not answer within") {
        return true;
    }
    let lower = format!("{message}\n{detail}").to_lowercase();
    if lower.contains("dial tcp") {
        return false;
    }
    [
        "connection reset",
        "i/o timeout",
        "unexpected eof",
        "broken pipe",
    ]
    .iter()
    .any(|w| lower.contains(w))
}

/// Whether `gh repo create`'s output says it made the repository but could not add it as a
/// remote (`Unable to add remote "origin"`).
pub fn remote_not_added(output: &str) -> bool {
    output.to_lowercase().contains("unable to add remote")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notice::notice;

    #[test]
    fn names_follow_githubs_rules() {
        for ok in [
            "cat",
            "Cat-2",
            "my.repo",
            "a_b",
            ".github",
            "x",
            &"a".repeat(100),
        ] {
            assert_eq!(check_name(ok), Ok(()), "{ok}");
        }
        let refused = |name: &str| check_name(name).unwrap_err();
        assert_eq!(refused(""), "Name the repository.");
        assert_eq!(
            refused("my cat"),
            "A name cannot have a space in it: GitHub takes letters, digits, ., - and _."
        );
        assert!(refused("cat/dog").contains("\u{201c}/\u{201d}"));
        assert!(refused("Kätzchen").contains("\u{201c}ä\u{201d}"));
        assert!(refused("a\tb").contains("a control character"));
        assert_eq!(
            refused(&"a".repeat(101)),
            "A name is at most 100 characters; this one is 101."
        );
        assert_eq!(
            refused("."),
            "A repository cannot be named \u{201c}.\u{201d}."
        );
        assert_eq!(
            refused(".."),
            "A repository cannot be named \u{201c}..\u{201d}."
        );
        assert_eq!(refused("-cat"), "A name cannot start with -.");
        assert_eq!(refused("cat.git"), "A name cannot end in .git.");
        assert_eq!(refused("cat.GIT"), "A name cannot end in .git.");
    }

    #[test]
    fn a_folders_name_is_made_valid() {
        for (folder, name) in [
            ("cat", "cat"),
            ("My Project (2)", "My-Project-2"),
            ("  spaced  out  ", "spaced-out"),
            ("Kätzchen", "K-tzchen"),
            ("cat.git", "cat"),
            ("--cat--", "cat"),
            ("cat-.git", "cat"),
            ("über", "ber"),
            ("日本", ""),
            ("..", ""),
            (".", ""),
            ("", ""),
            (".github", ".github"),
        ] {
            assert_eq!(suggest_name(folder), name, "{folder:?}");
        }
        let long = suggest_name(&format!("{}-x", "a".repeat(99)));
        assert_eq!(long, "a".repeat(99));
        // What it suggests is always taken, or empty.
        for folder in ["a b c", "x.git.git", "-", "a\u{301}", "repo (copy).git"] {
            let s = suggest_name(folder);
            assert!(s.is_empty() || check_name(&s).is_ok(), "{folder:?} → {s:?}");
        }
    }

    #[test]
    fn owners_and_descriptions() {
        for ok in ["octo", "octo-cat", "octo_acme", "A1"] {
            assert!(is_owner(ok), "{ok}");
        }
        for bad in ["", "-octo", "octo.cat", "octo/cat", "oc to", "..", "o$"] {
            assert!(!is_owner(bad), "{bad}");
        }
        assert_eq!(check_description(""), Ok(()));
        assert_eq!(check_description("Purrs on command"), Ok(()));
        assert_eq!(
            check_description("two\nlines").unwrap_err(),
            "A description is one line."
        );
        assert!(check_description(&"é".repeat(351)).is_err());
        assert_eq!(check_description(&"é".repeat(350)), Ok(()));
    }

    #[test]
    fn gh_is_told_exactly_what_was_chosen() {
        assert_eq!(
            create_args("octo/cat", true, ""),
            [
                "repo",
                "create",
                "octo/cat",
                "--private",
                "--source=.",
                "--remote",
                "origin"
            ]
        );
        assert_eq!(
            create_args("ghe.example.com/team/cat", false, "  -Purrs --on command  "),
            [
                "repo",
                "create",
                "ghe.example.com/team/cat",
                "--public",
                "--description=-Purrs --on command",
                "--source=.",
                "--remote",
                "origin"
            ]
        );
        assert_eq!(create_args("octo/cat", false, "   ").len(), 7);
    }

    #[test]
    fn owners_are_read_from_gh() {
        let answer = serde_json::json!({"data": {"viewer": {"login": "octo", "organizations": {"nodes": [
            {"login": "zeta-org", "viewerCanCreateRepositories": true},
            {"login": "Acme", "viewerCanCreateRepositories": true},
            {"login": "readonly", "viewerCanCreateRepositories": false},
            {"login": "--bad", "viewerCanCreateRepositories": true},
            {"login": "acme", "viewerCanCreateRepositories": true},
            {"login": "octo", "viewerCanCreateRepositories": true},
            null
        ]}}}});
        let owners = parse_owners(answer.to_string().as_bytes(), "github.com").unwrap();
        assert_eq!(owners.login.as_deref(), Some("octo"));
        assert_eq!(owners.orgs, ["Acme", "zeta-org"]);
        assert_eq!(owners.problem, None);
        let none = serde_json::json!({"data": {"viewer": {"login": "octo"}}});
        assert!(
            parse_owners(none.to_string().as_bytes(), "github.com")
                .unwrap()
                .orgs
                .is_empty()
        );
        let failed = serde_json::json!({"errors": [{"message": "API rate limit exceeded"}]});
        assert_eq!(
            parse_owners(failed.to_string().as_bytes(), "github.com").unwrap_err(),
            "API rate limit exceeded"
        );
        assert!(parse_owners(b"<html>", "github.com").is_err());
    }

    fn failed(message: &str) -> GhFailure {
        GhFailure::Failed {
            message: message.to_owned(),
            detail: message.to_owned(),
        }
    }

    #[test]
    fn each_failure_says_what_happened_and_what_to_do() {
        let say = |f: &GhFailure| {
            let (message, field) = create_failure(f, "github.com", "acme", "cat");
            (notice(&message).plain(), field)
        };
        let (m, field) = say(&GhFailure::NoGh);
        assert!(m.starts_with("The GitHub CLI (gh) was not found."), "{m}");
        assert!(m.contains("cli.github.com"), "{m}");
        assert_eq!(field, None);
        let (m, _) = say(&GhFailure::SignedOut("x".into()));
        assert_eq!(
            m,
            "gh is not signed in to github.com. Run gh auth login in a terminal, then try again."
        );
        let (m, field) = say(&failed(
            "GraphQL: Name already exists on this account (createRepository)",
        ));
        assert_eq!(m, "acme/cat exists on GitHub already. Choose another name.");
        assert_eq!(field, Some(InputField::Name));
        let (m, field) = say(&failed(
            "GraphQL: octo does not have the correct permissions to execute `CreateRepository` (createRepository)",
        ));
        assert!(
            m.starts_with("You cannot create repositories in acme."),
            "{m}"
        );
        assert_eq!(field, Some(InputField::Owner));
        let (m, field) = say(&failed(
            "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com",
        ));
        assert_eq!(
            m,
            "github.com could not be reached. Nothing was created. Check the connection, then try again."
        );
        assert_eq!(field, None);
        let (m, _) = say(&failed("GraphQL: API rate limit exceeded for user ID 1."));
        assert!(m.starts_with("github.com's rate limit was reached."), "{m}");
        let (m, _) = say(&failed("gh did not answer within 60 s."));
        assert!(m.contains("may have created acme/cat"), "{m}");
        // The connection broke after the request went out: maybe made.
        let reset = failed(
            "Post \"https://api.github.com/graphql\": read tcp 10.0.0.2:5->1.2.3.4:443: read: connection reset by peer",
        );
        assert!(may_have_made(&reset));
        let (m, _) = say(&reset);
        assert_eq!(
            m,
            "github.com stopped answering. GitHub may have created acme/cat all the same: look there before trying again."
        );
        // Never connected: nothing made.
        let refused = failed(
            "Post \"https://api.github.com/graphql\": dial tcp: lookup api.github.com: no such host",
        );
        assert!(!may_have_made(&refused));
        assert!(say(&refused).0.contains("Nothing was created"));
        assert!(!may_have_made(&GhFailure::NoGh));
        let (m, field) = say(&failed(
            "HTTP 404: Not Found (https://api.github.com/users/acme)",
        ));
        assert!(m.starts_with("GitHub has no account named acme."), "{m}");
        assert_eq!(field, Some(InputField::Owner));
        let (m, field) = say(&failed("something odd"));
        assert_eq!(m, "gh could not create the repository. Something odd.");
        assert_eq!(field, None);
        assert!(remote_not_added("X Unable to add remote \"origin\""));
        assert!(!remote_not_added("https://github.com/acme/cat"));
    }
}
