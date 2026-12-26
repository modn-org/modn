use super::manifest::valid_id;
use super::mirrors::CatalogHost;
#[cfg(test)]
pub(super) use super::store::BucketStore;
use super::store::{MODULE_MANIFEST, MODULE_SCRIPT};
#[cfg(test)]
pub(super) use super::sync::catalog_source_error;
use super::sync::{CatalogTransport, FetchedCatalog};
use super::trust::ModuleTrustState;
pub use super::verify::CatalogSigner;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

mod fetch;

use self::fetch::clone_catalog;

/// An explicitly selected community catalog remote and branch, tag or commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct GitCatalogSource {
    /// HTTPS remote or absolute local path. Local paths support offline fixtures.
    pub remote: String,
    /// Exact Git revision expression. Option-like and reflog expressions are refused.
    pub reference: String,
}

/// Source, commit and signer published together with a validated catalog pointer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct GitCatalogRevision {
    /// Explicit source retained for subsequent updates.
    pub source: GitCatalogSource,
    /// Full resolved Git commit identifier.
    pub commit: String,
    /// Signer key pinned at first sync.
    pub signer: CatalogSigner,
}

/// Stored form that can still read a registration written before signing.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredGitCatalogRevision {
    pub(super) source: GitCatalogSource,
    pub(super) commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) signer: Option<CatalogSigner>,
}

impl StoredGitCatalogRevision {
    pub(super) fn revision(self, name: &str) -> Result<GitCatalogRevision> {
        let signer = self.signer.with_context(|| {
            format!(
                "Bucket {name} was registered before catalog signing; remove it and sync it again."
            )
        })?;
        Ok(GitCatalogRevision {
            source: self.source,
            commit: self.commit,
            signer,
        })
    }
}

impl From<GitCatalogRevision> for StoredGitCatalogRevision {
    fn from(revision: GitCatalogRevision) -> Self {
        Self {
            source: revision.source,
            commit: revision.commit,
            signer: Some(revision.signer),
        }
    }
}

pub(super) fn git(directory: &Path, arguments: &[&str]) -> Result<String> {
    let hooks = crate::git::empty_hooks()?;
    crate::git::run(
        &crate::git::GitEnvironment {
            directory,
            hooks: hooks.path(),
            allow_file: true,
        },
        arguments,
    )
}

pub(super) fn validate_tree(root: &Path, directory: &Path, trust: ModuleTrustState) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() || (!kind.is_dir() && !kind.is_file()) {
            bail!("catalog contains a non-regular entry");
        }
        let relative = entry.path();
        let relative = relative
            .strip_prefix(root)
            .context("catalog module path outside root")?;
        let parts: Vec<&OsStr> = relative
            .components()
            .filter_map(|component| match component {
                Component::Normal(name) => Some(name),
                _ => None,
            })
            .collect();
        if parts.first() == Some(&OsStr::new("games")) {
            if !matches!(trust, ModuleTrustState::Main | ModuleTrustState::Trusted) {
                continue;
            }
            let valid = match parts.as_slice() {
                [_] => kind.is_dir(),
                [_, game] => kind.is_dir() && valid_id(&game.to_string_lossy()),
                [_, game, name] => {
                    kind.is_file()
                        && valid_id(&game.to_string_lossy())
                        && matches!(name.to_str(), Some(MODULE_MANIFEST | MODULE_SCRIPT))
                }
                _ => false,
            };
            if !valid {
                bail!("catalog game modules are only supported under games/<game-id>/");
            }
        }
        if kind.is_dir() {
            validate_tree(root, &entry.path(), trust)?;
        }
    }
    Ok(())
}

impl GitCatalogSource {
    /// Construct a source. Sync validates it before running Git.
    #[must_use]
    pub fn new(remote: String, reference: String) -> Self {
        Self { remote, reference }
    }

    pub(super) fn validate(&self) -> Result<()> {
        let local = PathBuf::from(&self.remote);
        let https = self.remote.strip_prefix("https://").is_some_and(|rest| {
            let host = rest.split('/').next().unwrap_or_default();
            !host.is_empty() && !host.contains(['@', '?', '#', '\\', ':'])
        });
        if (!https && !local.is_absolute())
            || self.remote.chars().any(char::is_control)
            || self.remote.contains('\\') && https
            || self.reference.is_empty()
            || self.reference.len() > 200
            || self.reference.starts_with('-')
            || self.reference.contains("..")
            || !self
                .reference
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
        {
            bail!("invalid Git catalog remote or revision");
        }
        Ok(())
    }
}

pub(super) struct GitTransport;

impl CatalogTransport for GitTransport {
    fn fetch(&mut self, attempt: &Path, host: &CatalogHost) -> Result<FetchedCatalog> {
        let source = host.git_source().context("not a Git catalog host")?;
        let (tree, commit) = clone_catalog(attempt, &source)?;
        Ok(FetchedCatalog {
            tree,
            commit: Some(commit),
        })
    }
}

#[cfg(test)]
mod expected_fingerprint_tests;
#[cfg(test)]
mod publish_order_tests;
#[cfg(test)]
mod replay_tests;
#[cfg(test)]
mod snapshot_tests;
#[cfg(test)]
mod statement_tests;
#[cfg(test)]
mod tree_tests;

#[cfg(test)]
pub(crate) mod tests;
