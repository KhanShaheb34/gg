//! The accounts the Create repository dialog offers (the pure parts are [`crate::publish`];
//! the repository is made by the `repo_create` operation): one read-only `gh api graphql`
//! ([`OWNERS_QUERY`]) per GitHub host gg knows `gh` is signed in to (github.com, and the
//! GitHub hosts of the open repositories' remotes and of the Pull requests page, each as
//! [`RepoManager::is_github_host`] tells them), all at once, in a folder of no repository.
//! `gh` missing, signed out, rate limited or offline are said as the Pull requests page says
//! them. A host other than github.com whose accounts could not be read is left out.

use super::inbox::{gh_name, neutral_dir};
use crate::dto::InboxProblem;
use crate::gh::{Gh, GhFailure};
use crate::git::runner::{CmdKind, StdinPolicy};
use crate::hosts::RemoteRepo;
use crate::inbox::problem_of;
use crate::publish::{HostOwners, OWNERS_QUERY, parse_owners};
use crate::repo::manager::{RepoManager, lock};

/// The host offered first, and always.
const MAIN_HOST: &str = "github.com";

impl RepoManager {
    /// The accounts a new repository can be made under, per GitHub host, github.com first
    /// (see the module comment).
    pub async fn repo_create_owners(&self) -> Vec<HostOwners> {
        let hosts = self.create_hosts().await;
        let Some((program, tool_path)) = self.tool_program_at(None, gh_name()) else {
            return vec![failed(MAIN_HOST, &GhFailure::NoGh)];
        };
        let cwd = neutral_dir();
        let mut asked = tokio::task::JoinSet::new();
        for (rank, host) in hosts.into_iter().enumerate() {
            let on = RemoteRepo {
                host: host.clone(),
                web: host.clone(),
                owner: String::new(),
                name: String::new(),
            };
            let gh = Gh::new(
                &self.runner,
                program.clone(),
                tool_path.clone(),
                &cwd,
                &on,
                self.gh_limit(),
            );
            asked.spawn(async move { (rank, owners_on(gh, &host).await) });
        }
        let mut answers = Vec::new();
        while let Some(done) = asked.join_next().await {
            if let Ok(done) = done {
                answers.push(done);
            }
        }
        answers.sort_by_key(|(rank, _)| *rank);
        answers
            .into_iter()
            .map(|(_, answer)| answer)
            .filter(|a| a.host == MAIN_HOST || a.problem.is_none())
            .collect()
    }

    /// github.com, then the other GitHub hosts gg knows of: those of the open repositories'
    /// remotes, and those the Pull requests page lists, each once.
    async fn create_hosts(&self) -> Vec<String> {
        let mut hosts = vec![MAIN_HOST.to_owned()];
        let repos: Vec<_> = lock(&self.repos).values().cloned().collect();
        for repo in repos {
            let Ok(facts) = self.remote_facts(&repo, &repo.runner, &repo.root).await else {
                continue;
            };
            let names: Vec<String> = facts.remote_names().map(str::to_owned).collect();
            for name in names {
                if let Some(on) = self.on_github(&repo, &repo.runner, &facts, &name).await
                    && !hosts.contains(&on.host)
                {
                    hosts.push(on.host);
                }
            }
        }
        for host in self.inbox_host_names() {
            if !hosts.contains(&host) && self.is_github_host(&host).await {
                hosts.push(host);
            }
        }
        hosts
    }
}

/// Why the accounts on `host` could not be read, said as the Pull requests page says it.
fn failed(host: &str, failure: &GhFailure) -> HostOwners {
    let (problem, message) = problem_of(failure, host);
    let message = match (problem, failure) {
        (InboxProblem::Failed, GhFailure::Failed { message, .. }) => {
            format!("Could not read your accounts: {message}")
        }
        _ => message.replace("then refresh", "then try again"),
    };
    HostOwners::failed(host, problem, message, Some(failure.detail()))
}

/// The accounts on `host`, asked of `gh` (`None`: it cannot be named to gh), or why not.
async fn owners_on(gh: Option<Gh>, host: &str) -> HostOwners {
    let Some(gh) = gh else {
        return failed(host, &GhFailure::NoGh);
    };
    let query = format!("query={OWNERS_QUERY}");
    let args = ["api", "graphql", "--hostname", host, "-f", &query];
    match gh.run(&args, CmdKind::Read, StdinPolicy::Null).await {
        Ok(Ok(out)) => parse_owners(&out.stdout, host).unwrap_or_else(|why| {
            failed(
                host,
                &GhFailure::Failed {
                    message: why.clone(),
                    detail: why,
                },
            )
        }),
        Ok(Err(failure)) => failed(host, &failure),
        Err(e) => HostOwners::failed(
            host,
            InboxProblem::Failed,
            format!("Could not read your accounts: {}", e.message),
            e.detail,
        ),
    }
}
