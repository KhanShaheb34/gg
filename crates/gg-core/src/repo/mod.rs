//! Open repositories: their in-memory state, the background log loader and the manager
//! that ties them together.

mod base;
mod branch_files;
pub mod clone;
mod diff;
mod fetch;
mod file_log;
mod inbox;
mod loader;
mod manager;
mod pr_details;
pub(crate) mod prs;
mod publish;
pub mod state;
mod untracked;

pub use diff::patch_diff;
pub(crate) use manager::{Repo, canonical, canonical_paths, unknown_repo};
pub use manager::{RepoManager, WorktreeMemory};
