//! Kind-neutral signed catalog sync pipeline.
//!
//! Both Git and ZIP catalogs share locking, stored followed-key enforcement,
//! candidate/mirror ordering, signature/sequence/relocation verification,
//! commit-before-publish module activation, and snapshot retirement.

use super::expectation::CatalogExpectation;
use super::followed::{enforce_followed_expectation, FollowedCatalog};
use super::git::{validate_tree, GitTransport};
use super::lock::{acquire_lock, LOCK_WAIT};
use super::manifest::valid_id;
use super::mirrors::{
    check_mirror_kinds, read_mirrors, read_relocation, CatalogHost, CatalogSyncTrace,
};
use super::revision::{CatalogKind, CatalogRevision};
use super::rotation::{CatalogKeyChange, KeyChangeKind};
use super::sequence::{CatalogWarning, SignedSequence};
use super::store::BucketStore;
use super::trust::ModuleTrustState;
use super::verify::verify_catalog_tree;
use super::zip_source::{ZipCatalogSource, ZipTransport};
use crate::bucket_digest::catalog_digest;
use crate::error::{code_of, coded, ErrorCode};
use crate::game_modules::{ignored_catalog_modules, stage_catalog_modules_at, CatalogModuleReport};
use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

#[cfg(test)]
pub(super) mod fixtures;
mod hosts;
#[cfg(test)]
mod request_tests;

use self::hosts::{
    fetch_first, record_candidates, redirect_known, registered_candidates, Candidates,
};

/// Where one catalog sync fetches from.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub enum CatalogSyncSource<'a> {
    /// The registered primary and its stored mirrors.
    #[default]
    Registered,
    /// An explicit host, which registers an unregistered name. It must equal
    /// the registered primary of a registered name.
    Host(&'a CatalogHost),
    /// The hosts of one signed followed-key record. The sync skips hosts of
    /// another source kind and keeps the registration until it verifies.
    RecordHosts(&'a [CatalogHost]),
}

/// What one catalog sync fetches and requires.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct CatalogSyncRequest<'a> {
    /// Where the sync fetches from.
    pub source: CatalogSyncSource<'a>,
    /// The signer and content that the sync requires.
    pub expected: Option<&'a CatalogExpectation>,
    /// Followed-key state to store atomically with publication.
    pub followed: Option<&'a FollowedCatalog>,
}

impl<'a> CatalogSyncRequest<'a> {
    /// Construct a request. A `followed` state or record hosts need `expected`.
    #[must_use]
    pub const fn new(
        source: CatalogSyncSource<'a>,
        expected: Option<&'a CatalogExpectation>,
        followed: Option<&'a FollowedCatalog>,
    ) -> Self {
        Self {
            source,
            expected,
            followed,
        }
    }
}

/// Result of one explicit catalog sync.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CatalogSync {
    /// The published source, content identity and signer pin.
    #[serde(flatten)]
    pub revision: CatalogRevision,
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
    pub warnings: Vec<CatalogWarning>,
    /// Game module releases imported or ignored during this sync.
    pub modules: CatalogModuleReport,
    /// The primary, the source that served the revision and any failures.
    pub trace: CatalogSyncTrace,
}

pub(super) struct FetchedCatalog {
    pub(super) tree: PathBuf,
    /// The fetched commit. A catalog without one is identified by its digest.
    pub(super) commit: Option<String>,
}

pub(super) trait CatalogTransport {
    fn fetch(&mut self, attempt: &Path, host: &CatalogHost) -> Result<FetchedCatalog>;
}

impl BucketStore {
    /// Fetch, verify and validate one signed catalog before publication.
    ///
    /// `open_zip` opens the body of a ZIP host. A Git catalog never calls it.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::BucketFingerprintMismatch`] for another signer,
    /// [`ErrorCode::DigestMismatch`] for another catalog digest and
    /// [`ErrorCode::CatalogUnreachable`] when no host serves the catalog. It
    /// also refuses a source that differs from the registered one.
    pub fn sync(
        &self,
        name: &str,
        request: &CatalogSyncRequest<'_>,
        open_zip: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
    ) -> Result<CatalogSync> {
        if request.expected.is_none()
            && (request.followed.is_some()
                || matches!(request.source, CatalogSyncSource::RecordHosts(_)))
        {
            bail!("a followed catalog sync needs a signer key expectation");
        }
        Self::check_registry_root(&self.root)?;
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved catalog name");
        }
        let kind = match request.source {
            CatalogSyncSource::Host(host) => host.kind(),
            CatalogSyncSource::Registered | CatalogSyncSource::RecordHosts(_) => {
                registered_kind(self, name)?
            }
        };
        match kind {
            CatalogKind::Git => sync_catalog(self, &mut GitTransport, kind, name, request),
            CatalogKind::Zip => sync_catalog(
                self,
                &mut ZipTransport { open: open_zip },
                kind,
                name,
                request,
            ),
        }
    }
}

fn registered_kind(store: &BucketStore, name: &str) -> Result<CatalogKind> {
    let registrations = store.registrations()?;
    let Some(registration) = registrations.get(name) else {
        bail!("provide a source for registration; changing a registered source is refused");
    };
    registration.kind().with_context(|| {
        format!(
            "bucket {name} is not a signed catalog; remove it and sync it again to change its source kind"
        )
    })
}

fn previous_revision(
    store: &BucketStore,
    kind: CatalogKind,
    name: &str,
) -> Result<Option<CatalogRevision>> {
    match store.registrations()?.get(name) {
        None => Ok(None),
        Some(registration) if registration.kind() == Some(kind) => registration.revision(name),
        Some(_) => bail!(
            "bucket {name} is not a {kind} catalog; remove it and sync it again to change its source kind"
        ),
    }
}

fn sync_catalog(
    store: &BucketStore,
    transport: &mut dyn CatalogTransport,
    kind: CatalogKind,
    name: &str,
    request: &CatalogSyncRequest<'_>,
) -> Result<CatalogSync> {
    let CatalogSyncRequest {
        source,
        expected,
        followed: follow_update,
    } = *request;
    fs::create_dir_all(&store.root)?;
    let lock_path = store.root.join(".git-sync.lock");
    let _lock = acquire_lock(
        &lock_path,
        "unsafe catalog lock",
        kind.lock_busy(),
        LOCK_WAIT,
    )?;

    // Enforce any stored followed-key state unconditionally under the lock,
    // even when a caller passes no expectation or a conflicting one on a
    // registered bucket.
    let registered = store.registrations()?.contains_key(name);
    let stored_followed = store.followed_catalog(name)?;
    let enforced_follow = enforce_followed_expectation(
        name,
        registered,
        expected,
        stored_followed.as_ref(),
        follow_update,
    )?;
    let effective_expected = expected.or(enforced_follow.as_ref());

    let previous = previous_revision(store, kind, name)?;
    let trust = match &previous {
        None => ModuleTrustState::Untrusted,
        Some(_) => store.module_trust(name)?,
    };
    let registered_host = previous.as_ref().map(CatalogRevision::host);
    let (primary, record_hosts) = match (source, registered_host) {
        (CatalogSyncSource::Host(host), None) => (host.clone(), None),
        (CatalogSyncSource::Host(host), Some(registered)) if *host == registered => {
            (registered, None)
        }
        (CatalogSyncSource::Registered, Some(registered)) => (registered, None),
        (CatalogSyncSource::RecordHosts(hosts), Some(registered)) => (registered, Some(hosts)),
        _ => bail!("provide a source for registration; changing a registered source is refused"),
    };
    let primary = effective_expected
        .filter(|expected| expected.is_known_bucket())
        .and_then(|_| redirect_known(&primary))
        .unwrap_or(primary);

    let Candidates {
        primary,
        sources,
        failures,
    } = match record_hosts {
        Some(hosts) => record_candidates(kind, name, hosts)?,
        None => registered_candidates(store, kind, name, primary, previous.is_some())?,
    };

    let mut failed_sources = failures;
    let stage = tempfile::Builder::new()
        .prefix(kind.stage_prefix())
        .tempdir_in(&store.root)?;
    let (fetched, served_by) =
        match fetch_first(transport, name, &sources, &stage, &mut failed_sources) {
            Ok(result) => result,
            Err(error) => {
                if code_of(&error) == Some(ErrorCode::GitProcessTreeNotStopped) {
                    let _ = stage.keep();
                }
                return Err(error);
            }
        };
    let catalog = fetched.tree;
    let stored_sequence = store.stored_sequence(name)?;
    let label = verify_label(name, &served_by);
    let verification = verify_catalog_tree(
        &catalog,
        name,
        &label,
        previous.as_ref().map(CatalogRevision::signer),
        effective_expected,
        stored_sequence.as_ref(),
        store.clock_seconds(),
    )
    .map_err(|error| catalog_source_error(&served_by.label(), error))?;

    let trust = match verification.key_change.as_ref().map(|change| change.kind) {
        Some(KeyChangeKind::Revoked) => ModuleTrustState::Untrusted,
        _ => trust,
    };
    validate_tree(&catalog, &catalog, trust)
        .map_err(|error| anyhow!("catalog source {} failed: {error:#}", served_by.label()))?;
    let mirrors = read_mirrors(&catalog)
        .map_err(|error| anyhow!("catalog source {} failed: {error:#}", served_by.label()))?;
    check_mirror_kinds(name, &served_by, &mirrors)
        .map_err(|error| anyhow!("catalog source {} failed: {error:#}", served_by.label()))?;
    let revision_sequence = verification
        .signed_sequence
        .as_ref()
        .map(SignedSequence::sequence);
    let relocation = read_relocation(&catalog, &served_by, revision_sequence)
        .map_err(|error| catalog_source_error(&served_by.label(), error))?;
    let moved_to = relocation.filter(|primary_host| primary_host != &primary);
    let published_host = moved_to
        .as_ref()
        .or(sources.first())
        .with_context(|| format!("catalog sync has no {kind} source"))?;
    let id = match fetched.commit {
        Some(commit) => commit,
        None => catalog_digest(&catalog)?.to_string(),
    };
    let revision = CatalogRevision::new(published_host, id, verification.signer);

    let previous_registration = match &previous {
        Some(_) => Some(store.registration(name)?),
        None => None,
    };
    let unchanged = previous
        .as_ref()
        .is_some_and(|prev| prev.id() == revision.id())
        && previous_registration
            .as_ref()
            .is_some_and(|registration| same_signing_files(&registration.path, &catalog));
    let published_path = match (&previous_registration, unchanged) {
        (Some(registration), true) => registration.path.clone(),
        _ => catalog.clone(),
    };
    let superseded = match (&previous_registration, unchanged) {
        (Some(registration), false) => Some(registration.path.clone()),
        _ => None,
    };
    let staged = if trust == ModuleTrustState::Trusted {
        Some(stage_catalog_modules_at(
            &store.roots,
            name,
            &revision.signer().key_id,
            &catalog,
        )?)
    } else {
        None
    };
    let ignored = match &staged {
        Some(staged) => staged.ignored().to_vec(),
        None => ignored_catalog_modules(&catalog)?,
    };

    // Validate the whole catalog and commit staged game modules before
    // publishing registration for BOTH Git and ZIP catalogs.
    let previous_followed = if let Some(followed) = follow_update {
        store
            .save_followed_catalog_locked(name, followed)
            .with_context(|| format!("cannot store the followed key of catalog {name}"))?;
        Some(stored_followed.as_ref())
    } else {
        None
    };
    let publish = || -> Result<_> {
        store.validate_catalog(name, &published_path, trust)?;
        let imported = match staged {
            Some(staged) => staged.commit()?,
            None => Vec::new(),
        };
        store.publish_catalog(
            name,
            published_path.clone(),
            revision.clone(),
            mirrors,
            trust == ModuleTrustState::Trusted,
            verification.accepted,
        )?;
        Ok(imported)
    };
    let imported = match publish() {
        Ok(imported) => imported,
        Err(error) => {
            if let Some(previous_followed) = previous_followed {
                if let Err(restore_error) =
                    store.restore_followed_catalog_locked(name, previous_followed)
                {
                    return Err(error.context(format!(
                        "the followed key of catalog {name} could not be restored: {restore_error:#}"
                    )));
                }
            }
            return Err(error);
        }
    };
    if !(unchanged && previous_registration.is_some()) {
        let _ = stage.keep();
    }
    store.purge_retired_catalog_snapshots();
    if let Some(superseded) = superseded {
        store.retire_catalog_snapshot(name, &superseded);
    }
    Ok(CatalogSync {
        revision,
        pinned: verification.pinned,
        key_change: verification.key_change,
        ignored_key_statements: verification.ignored_key_statements,
        sequence: verification.signed_sequence,
        warnings: verification.warnings,
        modules: CatalogModuleReport { imported, ignored },
        trace: CatalogSyncTrace {
            primary: primary.clone(),
            served_by,
            failed_sources,
            moved_from: moved_to.as_ref().map(|_| primary),
            moved_to,
        },
    })
}

fn verify_label(name: &str, host: &CatalogHost) -> String {
    match host {
        CatalogHost::Git { revision, .. } => format!("Git catalog {name} at {revision}"),
        CatalogHost::Zip { url } => format!("ZIP catalog {name} at {url}"),
    }
}

pub(crate) fn unreachable_catalog(name: &str, failed_sources: &[String]) -> anyhow::Error {
    coded(
        ErrorCode::CatalogUnreachable,
        format!(
            "catalog {name} could not be fetched from any source:\n{}",
            failed_sources.join("\n")
        ),
    )
}

pub(crate) fn catalog_source_error(label: &str, error: anyhow::Error) -> anyhow::Error {
    let message = format!("catalog source {label} failed: {error:#}");
    match code_of(&error) {
        Some(
            code @ (ErrorCode::BucketFingerprintMismatch
            | ErrorCode::CatalogRollback
            | ErrorCode::CatalogSequenceConflict
            | ErrorCode::DigestMismatch),
        ) => coded(code, message),
        _ => anyhow!(message),
    }
}

/// True when a published tree carries the same pinned key and signature files.
pub(super) fn same_signing_files(published: &Path, staged: &Path) -> bool {
    ["catalog.pub", "catalog.sig"].iter().all(|name| {
        match (fs::read(published.join(name)), fs::read(staged.join(name))) {
            (Ok(published), Ok(staged)) => published == staged,
            _ => false,
        }
    })
}
