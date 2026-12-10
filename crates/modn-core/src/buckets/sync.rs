//! Transport-parameterized signed catalog sync pipeline.
//!
//! Both Git and ZIP catalogs share locking, stored followed-key enforcement,
//! candidate/mirror ordering, signature/sequence/relocation verification,
//! commit-before-publish module activation, and snapshot retirement.

use super::expectation::CatalogExpectation;
use super::followed::FollowedCatalog;
use super::git::{validate_tree, StoredGitCatalogRevision};
use super::lock::{acquire_lock, LOCK_WAIT};
use super::manifest::valid_id;
use super::mirrors::{
    check_mirror_kinds, read_mirrors, read_relocation, CatalogHost, CatalogSyncTrace,
};
use super::rotation::{CatalogKeyChange, KeyChangeKind};
use super::sequence::{CatalogWarning, SignedSequence};
use super::store::BucketStore;
use super::trust::ModuleTrustState;
use super::verify::{verify_catalog_tree, CatalogSigner};
use super::zip_source::StoredZipCatalogRevision;
use crate::error::{code_of, coded, ErrorCode};
use crate::game_modules::{ignored_catalog_modules, stage_catalog_modules_at, CatalogModuleReport};
use anyhow::{anyhow, bail, Context, Result};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

pub(super) struct SyncOutcome<R> {
    pub(super) revision: R,
    pub(super) pinned: bool,
    pub(super) key_change: Option<CatalogKeyChange>,
    pub(super) ignored_key_statements: Vec<String>,
    pub(super) sequence: Option<SignedSequence>,
    pub(super) warnings: Vec<CatalogWarning>,
    pub(super) modules: CatalogModuleReport,
    pub(super) trace: CatalogSyncTrace,
}

pub(super) trait CatalogTransport {
    type Source: Clone + PartialEq + Eq;
    type Revision: Clone;
    type Fetched;

    const KIND_NAME: &'static str;
    const STAGE_PREFIX: &'static str;
    const LOCK_BUSY: &'static str;

    fn previous(&self, store: &BucketStore, name: &str) -> Result<Option<Self::Revision>>;
    fn previous_source(revision: &Self::Revision) -> &Self::Source;
    fn previous_signer(revision: &Self::Revision) -> &CatalogSigner;
    fn redirect_known(source: &Self::Source) -> Option<Self::Source>;
    fn validate_source(source: &Self::Source) -> Result<()>;
    fn host_of(source: &Self::Source) -> CatalogHost;
    fn source_from_host(host: &CatalogHost) -> Option<Self::Source>;
    fn fetch(&mut self, attempt: &Path, candidate: &Self::Source) -> Result<Self::Fetched>;
    fn fetched_path(fetched: &Self::Fetched) -> &Path;
    fn verify_label(name: &str, source: &Self::Source) -> String;
    fn build_revision(
        &self,
        published_source: Self::Source,
        fetched: &Self::Fetched,
        signer: CatalogSigner,
    ) -> Result<Self::Revision>;
    fn is_unchanged(previous: &Self::Revision, current: &Self::Revision) -> bool;
    fn registration_parts(
        revision: Self::Revision,
    ) -> (
        Option<StoredGitCatalogRevision>,
        Option<StoredZipCatalogRevision>,
    );
}

struct Candidates<S> {
    primary: CatalogHost,
    sources: Vec<S>,
    failures: Vec<String>,
}

pub(super) fn sync_catalog<T: CatalogTransport>(
    store: &BucketStore,
    transport: &mut T,
    name: &str,
    source: Option<T::Source>,
    expected: Option<&CatalogExpectation>,
    hosts: Option<&[CatalogHost]>,
    follow_update: Option<&FollowedCatalog>,
) -> Result<SyncOutcome<T::Revision>> {
    BucketStore::check_registry_root(&store.root)?;
    if !valid_id(name) || name == "main" {
        bail!("invalid or reserved {} catalog name", T::KIND_NAME);
    }
    fs::create_dir_all(&store.root)?;
    let lock_path = store.root.join(".git-sync.lock");
    let _lock = acquire_lock(&lock_path, "unsafe catalog lock", T::LOCK_BUSY, LOCK_WAIT)?;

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

    let previous = transport.previous(store, name)?;
    let trust = match &previous {
        None => ModuleTrustState::Untrusted,
        Some(_) => store.module_trust(name)?,
    };
    let source = match (source, previous.as_ref()) {
        (Some(source), None) => source,
        (None, Some(previous)) => T::previous_source(previous).clone(),
        (Some(source), Some(previous)) if source == *T::previous_source(previous) => source,
        _ => bail!("provide a source for registration; changing a registered source is refused"),
    };
    let source = effective_expected
        .filter(|expected| expected.is_known_bucket())
        .and_then(|_| T::redirect_known(&source))
        .unwrap_or(source);

    let Candidates {
        primary,
        sources,
        failures,
    } = collect_candidates::<T>(store, name, source, previous.is_some(), hosts)?;

    let mut failed_sources = failures;
    let stage = tempfile::Builder::new()
        .prefix(T::STAGE_PREFIX)
        .tempdir_in(&store.root)?;
    let (fetched, served_source) =
        match fetch_first(transport, name, &sources, &stage, &mut failed_sources) {
            Ok(result) => result,
            Err(error) => {
                if code_of(&error) == Some(ErrorCode::GitProcessTreeNotStopped) {
                    let _ = stage.keep();
                }
                return Err(error);
            }
        };
    let catalog = T::fetched_path(&fetched).to_path_buf();
    let served_by = T::host_of(&served_source);
    let stored_sequence = store.stored_sequence(name)?;
    let label = T::verify_label(name, &served_source);
    let verification = verify_catalog_tree(
        &catalog,
        name,
        &label,
        previous.as_ref().map(T::previous_signer),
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
    let published_source = match &moved_to {
        Some(host) => T::source_from_host(host)
            .with_context(|| format!("relocation must name a {} source", T::KIND_NAME))?,
        None => sources
            .first()
            .cloned()
            .with_context(|| format!("catalog sync has no {} source", T::KIND_NAME))?,
    };
    let revision = transport.build_revision(published_source, &fetched, verification.signer)?;

    let previous_registration = match &previous {
        Some(_) => Some(store.registration(name)?),
        None => None,
    };
    let unchanged = previous
        .as_ref()
        .is_some_and(|prev| T::is_unchanged(prev, &revision))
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
            &T::previous_signer(&revision).key_id,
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
        let (git, zip) = T::registration_parts(revision.clone());
        store.publish_catalog(
            name,
            published_path.clone(),
            git,
            zip,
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
    Ok(SyncOutcome {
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

fn enforce_followed_expectation(
    name: &str,
    registered: bool,
    expected: Option<&CatalogExpectation>,
    stored: Option<&FollowedCatalog>,
    follow_update: Option<&FollowedCatalog>,
) -> Result<Option<CatalogExpectation>> {
    if let Some(followed) = follow_update {
        if !matches!(
            expected,
            Some(CatalogExpectation::FollowedKey { key, .. }) if *key == followed.key
        ) {
            return Err(coded(
                ErrorCode::BucketFingerprintMismatch,
                format!(
                    "followed key {} does not match the sync expectation for catalog {name}",
                    followed.key.key_id()
                ),
            ));
        }
        if registered {
            if let Some(stored) = stored.filter(|stored| stored.key != followed.key) {
                return Err(coded(
                    ErrorCode::BucketFingerprintMismatch,
                    format!(
                        "catalog {name} already follows key {}; remove it before following a different key",
                        stored.key.key_id()
                    ),
                ));
            }
        }
    }
    let Some(stored) = stored else {
        return Ok(None);
    };
    if !registered && follow_update.is_some() {
        return Ok(None);
    }
    match expected {
        None => Ok(Some(CatalogExpectation::FollowedKey {
            key: stored.key.clone(),
            digest: None,
        })),
        Some(CatalogExpectation::FollowedKey { key, .. }) if *key != stored.key => Err(coded(
            ErrorCode::BucketFingerprintMismatch,
            format!(
                "catalog {name} already follows key {}; remove it before following a different key",
                stored.key.key_id()
            ),
        )),
        Some(CatalogExpectation::KnownFingerprint(expected_id))
            if *expected_id != stored.key.key_id() =>
        {
            Err(coded(
                ErrorCode::BucketFingerprintMismatch,
                format!(
                    "catalog {name} follows key {}, which does not match expected fingerprint {expected_id}",
                    stored.key.key_id()
                ),
            ))
        }
        Some(CatalogExpectation::FollowedKey { .. } | CatalogExpectation::KnownFingerprint(_)) => {
            Ok(None)
        }
    }
}

fn fetch_first<T: CatalogTransport>(
    transport: &mut T,
    name: &str,
    sources: &[T::Source],
    stage: &TempDir,
    failed_sources: &mut Vec<String>,
) -> Result<(T::Fetched, T::Source)> {
    for (index, candidate) in sources.iter().enumerate() {
        let attempt = stage.path().join(format!("source-{index}"));
        fs::create_dir_all(&attempt)?;
        match transport.fetch(&attempt, candidate) {
            Ok(fetched) => return Ok((fetched, candidate.clone())),
            Err(error) => {
                let code = code_of(&error);
                if code == Some(ErrorCode::Cancelled) {
                    return Err(error);
                }
                if code == Some(ErrorCode::GitProcessTreeNotStopped) {
                    return Err(error);
                }
                let _ = fs::remove_dir_all(&attempt);
                failed_sources.push(format!("{}: {error:#}", T::host_of(candidate).label()));
            }
        }
    }
    Err(unreachable_catalog(name, failed_sources))
}

fn collect_candidates<T: CatalogTransport>(
    store: &BucketStore,
    name: &str,
    source: T::Source,
    registered: bool,
    hosts: Option<&[CatalogHost]>,
) -> Result<Candidates<T::Source>> {
    if let Some(hosts) = hosts {
        let mut sources = Vec::new();
        for host in hosts {
            let Some(candidate) = T::source_from_host(host) else {
                continue;
            };
            T::validate_source(&candidate)
                .with_context(|| format!("invalid {} host {}", T::KIND_NAME, host.label()))?;
            if !sources.contains(&candidate) {
                sources.push(candidate);
            }
        }
        let Some(primary) = sources.first().cloned() else {
            bail!(
                "the signed record of catalog {name} names no {} host",
                T::KIND_NAME
            );
        };
        return Ok(Candidates {
            primary: T::host_of(&primary),
            sources,
            failures: Vec::new(),
        });
    }
    T::validate_source(&source)?;
    let primary = T::host_of(&source);
    let mut sources = vec![source];
    let mut failures = Vec::new();
    if registered {
        for mirror in store.stored_mirrors(name)? {
            let Some(candidate) = T::source_from_host(&mirror) else {
                continue;
            };
            if let Err(error) = T::validate_source(&candidate) {
                failures.push(format!("{}: {error:#}", mirror.label()));
                continue;
            }
            if !sources.contains(&candidate) {
                sources.push(candidate);
            }
        }
    }
    Ok(Candidates {
        primary,
        sources,
        failures,
    })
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
