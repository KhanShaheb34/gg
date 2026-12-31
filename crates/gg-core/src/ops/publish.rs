//! Making a GitHub repository for this one (`repo_create`), the only way gg adds a remote, and
//! only on the user's click: `gh repo create <owner>/<name> --private|--public
//! [--description=<text>] --source=. --remote origin` in the main worktree (see
//! [`crate::publish`]), which makes the repository on GitHub and adds it as `origin`; then,
//! when asked and the branch has a commit, gg's own push of that branch to `origin` with its
//! upstream set, as Publish does (its progress, its Stop, its explanations).
//!
//! Every way it can end says plainly where things stand: nothing made (gh missing, signed
//! out, the name taken, no permission in the organisation, no connection; the field it is
//! about when there is one); made but the push failed or was stopped (`origin` is kept, and
//! Push is offered again); stopped while `gh` ran (made and linked, or not linked, in which
//! case GitHub may have made it all the same: the page is offered to look). Once `gh` has
//! made it, a Stop no longer replaces the outcome: it says what was made.

use crate::dto::OpHint;
use crate::error::{CoreError, ErrorCode, Result};
use crate::gh::{GhFailure, created_url};
use crate::git::names::check_branch_name;
use crate::git::refs::read_remotes;
use crate::git::runner::{CmdKind, StdinPolicy};
use crate::hosts::{RemoteRepo, is_plain_host};
use crate::notice::{as_sentence, name as set_off, said};
use crate::ops::network::{push, ref_commit, remotes, upstream};
use crate::ops::{OpCtx, Step};
use crate::publish::{
    REMOTE, check_description, check_name, create_args, create_failure, is_owner, may_have_made,
    page_of, remote_not_added,
};

/// A `repo_create` request (see [`crate::dto::OpRequest::RepoCreate`]).
pub(crate) struct Request<'a> {
    pub host: &'a str,
    pub owner: &'a str,
    pub name: &'a str,
    pub private: bool,
    pub description: &'a str,
    /// The branch to push once it is made, if any.
    pub push: Option<&'a str>,
}

/// Checks a `repo_create` request without git or `gh`: a plain host, an owner and a name as
/// GitHub has them (`bad_name`, about the name, for a name it would refuse), a one-line
/// description, a branch name.
pub(crate) fn check(
    host: &str,
    owner: &str,
    name: &str,
    description: &str,
    push: Option<&str>,
) -> Result<()> {
    if !is_plain_host(host) {
        return Err(CoreError::new(
            ErrorCode::BadRequest,
            "That is not a GitHub host gg can name to gh.",
        ));
    }
    if !is_owner(owner) {
        return Err(CoreError::new(
            ErrorCode::BadRequest,
            "Choose the account or organisation that owns it.",
        )
        .about(crate::dto::InputField::Owner));
    }
    check_name(name).map_err(|why| {
        CoreError::new(ErrorCode::BadName, why).about(crate::dto::InputField::Name)
    })?;
    check_description(description).map_err(|why| CoreError::new(ErrorCode::BadRequest, why))?;
    if let Some(branch) = push {
        check_branch_name(branch)?;
    }
    Ok(())
}

/// A failure before anything was made.
fn refused(message: String) -> Step {
    Step::Failed {
        message,
        detail: String::new(),
        hints: Vec::new(),
    }
}

/// Whether the repository has a remote named `origin` now, read outside the operation's Stop
/// (after a Stop, its own commands no longer run).
async fn linked(ctx: &OpCtx<'_>) -> bool {
    read_remotes(&ctx.repo.runner, &ctx.cwd)
        .await
        .is_ok_and(|remotes| remotes.iter().any(|r| r == REMOTE))
}

/// Makes the repository `request` asks for (see the module comment).
pub(crate) async fn create(ctx: &OpCtx<'_>, request: Request<'_>) -> Result<Step> {
    let Request {
        host,
        owner,
        name,
        private,
        description,
        push: wanted,
    } = request;
    let repo = format!("{owner}/{name}");
    let page = page_of(host, owner, name);
    if remotes(ctx).await?.iter().any(|r| r == REMOTE) {
        return Ok(refused(said(
            "Nothing was created",
            format!(
                "This repository has a remote named {} already.",
                set_off(REMOTE)
            ),
        )));
    }
    if !ctx.manager.is_github_host(host).await {
        return Ok(refused(said(
            "Nothing was created",
            format!("{host} is not a GitHub host gh is signed in to."),
        )));
    }
    let on = RemoteRepo {
        host: host.to_owned(),
        web: host.to_owned(),
        owner: owner.to_owned(),
        name: name.to_owned(),
    };
    let Some(gh) = ctx.manager.gh(ctx.repo, &ctx.runner, &on).await else {
        return Ok(refused(
            create_failure(&GhFailure::NoGh, host, owner, name).0,
        ));
    };
    // Pushed after, when it has a commit: a branch not born yet is not.
    let branch = match wanted {
        Some(b) if ref_commit(ctx, &format!("refs/heads/{b}")).await?.is_some() => Some(b),
        _ => None,
    };

    ctx.step(&format!("Creating {repo} on {host}\u{2026}"));
    let args = create_args(gh.repo(), private, description);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ran = gh.run(&args, CmdKind::Write, StdinPolicy::Null).await;
    let open = |url: String| OpHint::OpenUrl {
        url,
        label: "Open on GitHub".to_owned(),
    };
    let retry = |b: &str| OpHint::Push {
        branch: b.to_owned(),
        remote: REMOTE.to_owned(),
    };

    if ctx.runner.is_stopped() {
        // What stands is said, not "Stopped." alone.
        ctx.keep_outcome_when_stopped();
        let detail = match &ran {
            Ok(Err(failure)) => failure.detail(),
            Err(e) => e.detail.clone().unwrap_or_default(),
            Ok(Ok(out)) => out.text(),
        };
        if linked(ctx).await {
            ctx.manager.reload_prs_for_new_remote(ctx.repo).await;
            let mut hints: Vec<OpHint> = branch.map(retry).into_iter().collect();
            hints.push(open(page));
            return Ok(Step::Failed {
                message: said(
                    format!("Created {repo} on GitHub; stopped before the push"),
                    format!("It is this repository's {} now.", set_off(REMOTE)),
                ),
                detail,
                hints,
            });
        }
        return Ok(Step::Failed {
            message: said(
                "Stopped",
                format!(
                    "GitHub may have created {repo} before gh was stopped: look there before \
                     trying again."
                ),
            ),
            detail,
            hints: vec![OpHint::OpenUrl {
                url: page,
                label: "Look on GitHub".to_owned(),
            }],
        });
    }

    let out = match ran? {
        Ok(out) => out,
        Err(failure) => {
            if remote_not_added(&format!("{}\n{}", failure.detail(), failure_line(&failure))) {
                return Ok(Step::Failed {
                    message: said(
                        format!("Created {repo} on GitHub, but not as this repository's origin"),
                        format!(
                            "gh could not add it as the remote {}. Nothing was pushed.",
                            set_off(REMOTE)
                        ),
                    ),
                    detail: failure.detail(),
                    hints: vec![open(page)],
                });
            }
            // gh added origin before it failed (it gave up waiting after making it): made, and
            // only the push is left.
            if linked(ctx).await {
                ctx.keep_outcome_when_stopped();
                ctx.manager.reload_prs_for_new_remote(ctx.repo).await;
                let mut hints: Vec<OpHint> = branch.map(retry).into_iter().collect();
                hints.push(open(page));
                return Ok(Step::Failed {
                    message: said(
                        format!("Created {repo} on GitHub, but gh did not finish"),
                        format!(
                            "It is this repository's {} now; nothing was pushed.",
                            set_off(REMOTE)
                        ),
                    ),
                    detail: failure.detail(),
                    hints,
                });
            }
            let (message, field) = create_failure(&failure, host, owner, name);
            if let Some(field) = field {
                *ctx.about.lock().unwrap_or_else(|e| e.into_inner()) = Some(field);
            }
            // It may have been made all the same: its page, to look.
            let hints = if may_have_made(&failure) {
                vec![OpHint::OpenUrl {
                    url: page,
                    label: "Look on GitHub".to_owned(),
                }]
            } else {
                Vec::new()
            };
            return Ok(Step::Failed {
                message,
                detail: failure.detail(),
                hints,
            });
        }
    };

    // Made: from here a Stop does not hide it.
    ctx.keep_outcome_when_stopped();
    let url = created_url(&out.text(), host).unwrap_or(page);
    let created = format!("Created {repo} on GitHub");
    if !linked(ctx).await {
        return Ok(Step::Failed {
            message: said(
                format!("{created}, but not as this repository's origin"),
                format!(
                    "gh did not add it as the remote {}. Nothing was pushed.",
                    set_off(REMOTE)
                ),
            ),
            detail: out.text(),
            hints: vec![open(url)],
        });
    }
    ctx.manager.reload_prs_for_new_remote(ctx.repo).await;

    let Some(branch) = branch else {
        let note = match wanted {
            Some(b) => format!(
                "Nothing was pushed: {} has no commits yet. Push it once you commit.",
                set_off(b)
            ),
            None => format!(
                "It is this repository's {}; nothing was pushed.",
                set_off(REMOTE)
            ),
        };
        return Ok(Step::DoneWith {
            message: said(created, note),
            detail: None,
            hints: vec![open(url)],
        });
    };

    ctx.step(&format!("Pushing {branch} to {REMOTE}\u{2026}"));
    let pushed = push(ctx, branch, REMOTE, None, false, None, None).await;
    if ctx.runner.is_stopped() {
        let detail = match pushed {
            Ok(Step::Failed { detail, .. } | Step::Stopped { detail, .. }) => detail,
            Err(e) => e.detail.unwrap_or_default(),
            Ok(_) => String::new(),
        };
        return Ok(Step::Failed {
            message: said(
                format!("{created}; the push was stopped"),
                format!(
                    "{} was not pushed. It is ready to push to {}.",
                    set_off(branch),
                    set_off(REMOTE)
                ),
            ),
            detail,
            hints: vec![retry(branch), open(url)],
        });
    }
    let failed = |why: String, detail: String| Step::Failed {
        message: said(format!("{created}, but the push failed"), why),
        detail,
        hints: vec![retry(branch), open(url.clone())],
    };
    Ok(match pushed {
        Ok(Step::Done(_) | Step::DoneWith { .. }) => {
            // The push sets the upstream only for a branch that had none: one that tracked
            // another remote's branch is moved to origin's, as the dialog said.
            let note = match set_upstream(ctx, branch).await? {
                None => format!(
                    "Pushed {} to {}, its upstream now.",
                    set_off(branch),
                    set_off(REMOTE)
                ),
                Some(why) => format!(
                    "Pushed {} to {}; its upstream could not be set: {why}",
                    set_off(branch),
                    set_off(REMOTE)
                ),
            };
            Step::DoneWith {
                message: said(created, note),
                detail: None,
                hints: vec![open(url.clone())],
            }
        }
        Ok(
            Step::Failed {
                message, detail, ..
            }
            | Step::Stopped { message, detail },
        ) => failed(as_sentence(&message), detail),
        Err(e) => failed(
            crate::notice::capitalized(&e.message),
            e.detail.unwrap_or_default(),
        ),
    })
}

/// Makes `origin/<branch>` the upstream of `branch` when it is not already (a branch that
/// tracked another remote's); why not, when git refused.
async fn set_upstream(ctx: &OpCtx<'_>, branch: &str) -> Result<Option<String>> {
    let target = format!("refs/heads/{branch}");
    if upstream(ctx, branch)
        .await?
        .is_some_and(|u| u.remote == REMOTE && u.remote_ref == target)
    {
        return Ok(None);
    }
    let out = ctx
        .git(&[
            "branch",
            &format!("--set-upstream-to={REMOTE}/{branch}"),
            branch,
        ])
        .await?;
    Ok((out.code != 0).then(|| {
        crate::notice::telling_line(&out.stderr)
            .unwrap_or_else(|| format!("git exited with code {}.", out.code))
    }))
}

/// The plain line of a failure of `gh`.
fn failure_line(failure: &GhFailure) -> String {
    match failure {
        GhFailure::Failed { message, .. } => message.clone(),
        _ => String::new(),
    }
}
