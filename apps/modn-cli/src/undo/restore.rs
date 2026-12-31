use crate::commands::UndoArgs;
use crate::download;
use crate::install_consent;
use crate::modules::content_root_appdata;
use crate::progress::Progress;
use anyhow::{bail, Context, Result};
use modn_core::archive::inspect;
use modn_core::buckets::PackageSource;
use modn_core::error::{coded, ErrorCode};
use modn_core::history::{HistoryKind, HistoryOperation, HistoryPackage, HistoryRelease};
use modn_core::manager_roots::ManagerRoots;
use modn_core::planning::{preview, PlanRequest, PreviewMode};
use modn_core::transactions::{
    CatalogReference, CatalogRelease, ManagedPackage, NativeInjectorPolicy, ProviderInstall,
    ReleaseDeclarations,
};
use modn_core::undo::UndoRestore;
use std::collections::BTreeSet;
use std::path::Path;

fn release_declarations(
    package: &HistoryPackage,
) -> Result<(&HistoryRelease, &ReleaseDeclarations)> {
    let release = package.release_before.as_ref().ok_or_else(|| {
        coded(
            ErrorCode::UndoFailed,
            format!(
                "{} has no recorded release to restore; install the release again",
                package.mod_id
            ),
        )
    })?;
    let declarations = release.declarations.as_ref().ok_or_else(|| {
        coded(
            ErrorCode::UndoFailed,
            format!(
                "{} was recorded before release declarations were stored; install the release again",
                package.mod_id
            ),
        )
    })?;
    Ok((release, declarations))
}

fn recorded_release(
    package: &HistoryPackage,
    release: &HistoryRelease,
    declarations: &ReleaseDeclarations,
) -> Result<CatalogRelease> {
    let reference = release.catalog.clone().ok_or_else(|| {
        coded(
            ErrorCode::UndoFailed,
            format!(
                "{} has no recorded catalog identity; install the release again",
                package.mod_id
            ),
        )
    })?;
    let mut rebuilt = CatalogRelease::new(reference, declarations.dependencies.clone())
        .with_conflicts(declarations.conflicts.clone())
        .with_native_injector(declarations.native_injector);
    if let Some(version) = &release.version {
        rebuilt = rebuilt.with_version(version.clone());
    }
    Ok(rebuilt)
}

fn approval(
    store: &modn_core::state::Store,
    installation: &Path,
    reference: Option<&CatalogReference>,
    args: &UndoArgs,
) -> Result<(Vec<String>, bool)> {
    let flags = install_consent::flags(args.allow_native_injector, &args.allow_executable);
    let stored = match reference {
        Some(reference) => install_consent::stored_approval(Some(store), installation, reference)?,
        None => None,
    };
    let approved = stored
        .as_ref()
        .map_or_else(|| flags.clone(), |stored| stored.union(&flags));
    Ok((
        approved.executables.into_iter().collect(),
        approved.native_injector,
    ))
}

#[derive(Clone, Copy)]
pub(super) enum RestoreCheck {
    Here,
    InCore,
}

pub(super) fn restores(
    store: &modn_core::state::Store,
    roots: &ManagerRoots,
    target: &HistoryOperation,
    args: &UndoArgs,
    progress: &Progress,
    check: RestoreCheck,
) -> Result<Vec<UndoRestore>> {
    let cache = roots.archive_cache();
    let mut restores = Vec::new();
    for package in &target.packages {
        let (release, declarations) = release_declarations(package)?;
        let provided = ProviderInstall::of_release(release);
        let rebuilt = match target.kind {
            HistoryKind::Update if provided.is_none() => {
                Some(recorded_release(package, release, declarations)?)
            }
            HistoryKind::Uninstall if release.catalog.is_some() => {
                Some(recorded_release(package, release, declarations)?)
            }
            _ => None,
        };
        let reference = rebuilt.as_ref().map(|rebuilt| &rebuilt.reference);
        let (approved, native_allowed) = approval(store, &target.installation, reference, args)?;
        let policy = if native_allowed && declarations.native_injector {
            NativeInjectorPolicy::Allow
        } else {
            NativeInjectorPolicy::Refuse
        };
        if let Some(rebuilt) = &rebuilt {
            rebuilt.ensure_native_injector_allowed(policy)?;
        }
        if let Some(provided) = &provided {
            provided.ensure_native_injector_allowed(policy)?;
        }
        if target.kind == HistoryKind::Update {
            let current = current_package(store, target, package)?;
            let game = &target.installation;
            if let Some(provided) = &provided {
                store.ensure_provider_dependents_accept(game, &current, provided)?;
            }
            if let Some(rebuilt) = &rebuilt {
                store.ensure_release_dependents_accept(game, &current, rebuilt)?;
            }
        }
        let source = release.source.as_ref().with_context(|| {
            format!(
                "{} was installed before releases were recorded; install it again",
                package.mod_id
            )
        })?;
        let archive_blake3 = release
            .archive_blake3
            .as_deref()
            .with_context(|| format!("{} has no recorded archive digest", package.mod_id))?;
        if matches!(source, PackageSource::Manual { .. })
            && cache.cached_by_pin(archive_blake3)?.is_none()
        {
            return Err(coded(
                ErrorCode::UndoSourceManual,
                format!(
                    "{} has a manual source and the cache holds no copy of its archive; put the archive in place with `modn install --file` instead",
                    package.mod_id
                ),
            ));
        }
        let version = release.version.as_deref().unwrap_or("0");
        let archive = download::acquire_recorded(
            &cache,
            &target.game_id,
            &package.mod_id,
            version,
            source,
            archive_blake3,
            progress,
        )?;
        if inspect(&archive)?.blake3 != archive_blake3 {
            return Err(coded(
                ErrorCode::DigestMismatch,
                format!(
                    "{}: restored archive does not match the recorded BLAKE3",
                    package.mod_id
                ),
            ));
        }
        let expected: Vec<_> = package
            .files
            .iter()
            .filter(|file| file.digest_before.is_some())
            .cloned()
            .collect();
        let plan = match target.kind {
            HistoryKind::Update => {
                let current = current_package(store, target, package)?;
                let replaced = current.paths();
                let appdata = content_root_appdata(roots, &target.game_id, &target.installation)?;
                preview(
                    &PlanRequest::new(roots, &target.game_id, &target.installation, &archive)
                        .with_mode(PreviewMode::Update {
                            replaced: &replaced,
                            replaced_package: Some(&current.id),
                        })
                        .with_store(Some(store))
                        .with_appdata(appdata.as_deref())
                        .with_approved(&approved),
                )?
            }
            HistoryKind::Uninstall => {
                let appdata = content_root_appdata(roots, &target.game_id, &target.installation)?;
                preview(
                    &PlanRequest::new(roots, &target.game_id, &target.installation, &archive)
                        .with_store(Some(store))
                        .with_appdata(appdata.as_deref())
                        .with_approved(&approved),
                )?
            }
            HistoryKind::Install => bail!("an install is undone by removing its packages"),
            _ => bail!("unknown history kind"),
        };
        if !plan.blockers.is_empty() {
            return Err(coded(
                ErrorCode::PlanBlocked,
                format!(
                    "{}: the recorded release cannot be restored{}",
                    package.mod_id,
                    plan.blocker_details()
                ),
            ));
        }
        let recorded: BTreeSet<(&str, &str)> = expected
            .iter()
            .map(|file| (file.root.as_str(), file.destination.as_str()))
            .collect();
        if let Some(shared) = plan
            .overrides
            .iter()
            .find(|entry| !recorded.contains(&(entry.root.as_str(), entry.destination.as_str())))
        {
            return Err(coded(
                ErrorCode::UndoFailed,
                format!(
                    "{}: another mod had priority for {} before the removal, and undo cannot restore that order; install the release again",
                    package.mod_id, shared.destination
                ),
            ));
        }
        if !plan.matches_record(&recorded) {
            let planned: BTreeSet<(&str, &str)> = plan
                .operations
                .iter()
                .map(|operation| (operation.root.as_str(), operation.destination.as_str()))
                .collect();
            let reason = match planned.difference(&recorded).next() {
                Some((_, extra)) if planned.is_superset(&recorded) => format!(
                    "the record does not hold {extra}, because another mod had priority for it or the game policy changed; install the release again"
                ),
                _ => "the current game policy maps this release to other roots or files than the record".to_owned(),
            };
            return Err(coded(
                ErrorCode::UndoFailed,
                format!("{}: {reason}", package.mod_id),
            ));
        }
        if matches!(target.kind, HistoryKind::Uninstall) {
            plan.ensure_replaceable()?;
        }
        if matches!(check, RestoreCheck::Here) {
            store.verify_restored_bytes_with_control(
                &archive,
                &plan,
                &expected,
                progress.control(),
            )?;
        }
        restores.push(
            UndoRestore::new(archive, plan, expected, rebuilt, approved, policy)
                .with_nexus(release.nexus.clone())
                .with_provider(provided),
        );
    }
    Ok(restores)
}

pub(super) fn current_package(
    store: &modn_core::state::Store,
    target: &HistoryOperation,
    package: &HistoryPackage,
) -> Result<ManagedPackage> {
    let id = package
        .package_id_after
        .as_deref()
        .context("history record has no installed package ID")?;
    store
        .installed(&target.installation)?
        .into_iter()
        .find(|installed| installed.id == id)
        .with_context(|| format!("managed package {id} is no longer installed"))
}
