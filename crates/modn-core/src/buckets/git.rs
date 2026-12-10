use super::expectation::CatalogExpectation;
use super::manifest::valid_id;
use super::mirrors::{CatalogHost, CatalogSyncTrace};
use super::rotation::CatalogKeyChange;
use super::sequence::SignedSequence;
use super::signature::CatalogKeyId;
use super::store::{BucketStore, MODULE_MANIFEST, MODULE_SCRIPT};
#[cfg(test)]
pub(super) use super::sync::catalog_source_error;
use super::sync::{sync_catalog, CatalogTransport, SyncOutcome};
use super::trust::ModuleTrustState;
pub use super::verify::CatalogSigner;
use crate::game_modules::CatalogModuleReport;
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

/// Result of one explicit Git catalog sync.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct GitCatalogSync {
    /// The published source, commit and signer pin.
    #[serde(flatten)]
    pub revision: GitCatalogRevision,
    /// True when this sync pinned the signer key.
    pub pinned: bool,
    /// Accepted rotation or revocation, when this revision carried one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_change: Option<CatalogKeyChange>,
    /// Published key statements that added no trust to this pin.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ignored_key_statements: Vec<String>,
    /// Parsed `sequence.json` from this revision, when present.
    #[serde(skip)]
    pub sequence: Option<SignedSequence>,
    /// Non-fatal warnings, such as an expired signed catalog.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<super::sequence::CatalogWarning>,
    /// Game module releases imported or ignored during this sync.
    pub modules: CatalogModuleReport,
    /// The primary, the source that served the revision and any failures.
    pub trace: CatalogSyncTrace,
}

impl From<SyncOutcome<GitCatalogRevision>> for GitCatalogSync {
    fn from(outcome: SyncOutcome<GitCatalogRevision>) -> Self {
        Self {
            revision: outcome.revision,
            pinned: outcome.pinned,
            key_change: outcome.key_change,
            ignored_key_statements: outcome.ignored_key_statements,
            sequence: outcome.sequence,
            warnings: outcome.warnings,
            modules: outcome.modules,
            trace: outcome.trace,
        }
    }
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

struct GitTransport;

impl CatalogTransport for GitTransport {
    type Source = GitCatalogSource;
    type Revision = GitCatalogRevision;
    type Fetched = (PathBuf, String);

    const KIND_NAME: &'static str = "Git";
    const STAGE_PREFIX: &'static str = "git-catalog-";
    const LOCK_BUSY: &'static str = "Git catalog sync already running";

    fn previous(&self, store: &BucketStore, name: &str) -> Result<Option<Self::Revision>> {
        let previous = store.git_revision(name)?;
        if previous.is_none() && store.registrations()?.contains_key(name) {
            bail!(
                "bucket {name} is not a Git catalog; remove it and sync it again to change its source kind"
            );
        }
        Ok(previous)
    }

    fn previous_source(revision: &Self::Revision) -> &Self::Source {
        &revision.source
    }

    fn previous_signer(revision: &Self::Revision) -> &CatalogSigner {
        &revision.signer
    }

    fn redirect_known(source: &Self::Source) -> Option<Self::Source> {
        super::test_hooks::known_source_redirect(&source.remote)
            .map(|remote| GitCatalogSource::new(remote, source.reference.clone()))
    }

    fn validate_source(source: &Self::Source) -> Result<()> {
        source.validate()
    }

    fn host_of(source: &Self::Source) -> CatalogHost {
        CatalogHost::from(source)
    }

    fn source_from_host(host: &CatalogHost) -> Option<Self::Source> {
        host.git_source()
    }

    fn fetch(&mut self, attempt: &Path, candidate: &Self::Source) -> Result<Self::Fetched> {
        clone_catalog(attempt, candidate)
    }

    fn fetched_path(fetched: &Self::Fetched) -> &Path {
        &fetched.0
    }

    fn verify_label(name: &str, source: &Self::Source) -> String {
        format!("Git catalog {name} at {}", source.reference)
    }

    fn build_revision(
        &self,
        published_source: Self::Source,
        fetched: &Self::Fetched,
        signer: CatalogSigner,
    ) -> Result<Self::Revision> {
        Ok(GitCatalogRevision {
            source: published_source,
            commit: fetched.1.clone(),
            signer,
        })
    }

    fn is_unchanged(previous: &Self::Revision, current: &Self::Revision) -> bool {
        previous.commit == current.commit
    }

    fn registration_parts(
        revision: Self::Revision,
    ) -> (
        Option<StoredGitCatalogRevision>,
        Option<super::zip_source::StoredZipCatalogRevision>,
    ) {
        (Some(revision.into()), None)
    }
}

impl BucketStore {
    /// Read the published Git revision without fetching.
    pub fn git_revision(&self, name: &str) -> Result<Option<GitCatalogRevision>> {
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved Git catalog name");
        }
        self.registered_git(name)
    }

    /// Explicitly fetch, check out, verify and validate a community catalog before publication.
    pub fn sync_git(
        &self,
        name: &str,
        source: Option<GitCatalogSource>,
    ) -> Result<GitCatalogRevision> {
        Ok(self.sync_git_with_signer(name, source)?.revision)
    }

    /// Same as [`Self::sync_git`], and reports whether this sync pinned the signer key.
    pub fn sync_git_with_signer(
        &self,
        name: &str,
        source: Option<GitCatalogSource>,
    ) -> Result<GitCatalogSync> {
        self.sync_git_bounded(name, source, None)
    }

    /// Same as [`Self::sync_git_with_signer`], and refuses a catalog whose
    /// `catalog.pub` key ID differs from `expected_fingerprint`.
    pub fn sync_git_with_expected_fingerprint(
        &self,
        name: &str,
        source: Option<GitCatalogSource>,
        expected_fingerprint: Option<&CatalogKeyId>,
    ) -> Result<GitCatalogSync> {
        let expected = expected_fingerprint
            .copied()
            .map(CatalogExpectation::KnownFingerprint);
        self.sync_git_bounded(name, source, expected.as_ref())
    }

    pub(in crate::buckets) fn sync_git_bounded(
        &self,
        name: &str,
        source: Option<GitCatalogSource>,
        expected: Option<&CatalogExpectation>,
    ) -> Result<GitCatalogSync> {
        let mut transport = GitTransport;
        sync_catalog(self, &mut transport, name, source, expected, None, None)
            .map(GitCatalogSync::from)
    }

    /// Sync a registered catalog from the hosts of one signed followed-key
    /// record, without changing the registration first.
    pub fn sync_git_from_hosts(
        &self,
        name: &str,
        hosts: &[CatalogHost],
        expected: &CatalogExpectation,
    ) -> Result<GitCatalogSync> {
        let mut transport = GitTransport;
        sync_catalog(
            self,
            &mut transport,
            name,
            None,
            Some(expected),
            Some(hosts),
            None,
        )
        .map(GitCatalogSync::from)
    }

    /// Sync a Git catalog while persisting `followed` atomically with
    /// publication under the sync lock.
    pub fn sync_git_following(
        &self,
        name: &str,
        source: Option<GitCatalogSource>,
        expected: &CatalogExpectation,
        followed: &super::FollowedCatalog,
    ) -> Result<GitCatalogSync> {
        let mut transport = GitTransport;
        sync_catalog(
            self,
            &mut transport,
            name,
            source,
            Some(expected),
            None,
            Some(followed),
        )
        .map(GitCatalogSync::from)
    }

    /// Sync a registered Git catalog from signed record hosts while persisting
    /// `followed` atomically with publication under the sync lock.
    pub fn sync_git_from_hosts_following(
        &self,
        name: &str,
        hosts: &[CatalogHost],
        expected: &CatalogExpectation,
        followed: &super::FollowedCatalog,
    ) -> Result<GitCatalogSync> {
        let mut transport = GitTransport;
        sync_catalog(
            self,
            &mut transport,
            name,
            None,
            Some(expected),
            Some(hosts),
            Some(followed),
        )
        .map(GitCatalogSync::from)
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
