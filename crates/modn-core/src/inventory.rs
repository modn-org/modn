//! Reconcile on-disk discovery against manager-owned SQLite records without writing to a game.
use crate::buckets::BucketStore;
use crate::content_root::{self, ContentRootHealth, ContentRootStatus};
use crate::game_modules::{content_root_spec, hidden_modules, ModuleRegistry, ModuleSelection};
use crate::integrity::{self, FileRoots, PathState};
use crate::manager_roots::ManagerRoots;
use crate::scan::{
    self, DetectedMod, Diagnostic, DoctorReport, IntegrityStatus, ScanReport, ScanRoot,
};
use crate::state::{recorded_root, RootKind, Store};
use anyhow::Result;
use std::collections::HashMap;
use std::path::Path;

use crate::transactions::ownership_key;

pub mod clusters;
pub mod findings;
mod folders;
pub(crate) mod generated;
pub mod profile_health;

#[cfg(test)]
mod attribution_tests;
#[cfg(test)]
mod folders_tests;
#[cfg(test)]
mod profile_health_tests;
#[cfg(test)]
mod required_package_tests;

struct OwnershipScan {
    report: ScanReport,
    health: Option<ContentRootHealth>,
    generated: Vec<generated::GeneratedFileCheck>,
}

/// Reconcile owned files using the selected game's ordinary Lua scan policy.
pub fn scan_with_ownership_for(
    roots: &ManagerRoots,
    store: &Store,
    game_id: &str,
    installation: &Path,
) -> Result<ScanReport> {
    scan_with_ownership_appdata(roots, store, game_id, installation, None)
}

/// Reconcile owned files with an explicit appdata base.
///
/// The explicit base keeps tests and embedding callers away from the real
/// user appdata directory. `None` uses the platform base when the module
/// declares a content root.
pub fn scan_with_ownership_appdata(
    roots: &ManagerRoots,
    store: &Store,
    game_id: &str,
    installation: &Path,
    appdata: Option<&Path>,
) -> Result<ScanReport> {
    Ok(scan_inner(roots, store, game_id, installation, appdata)?.report)
}

fn scan_inner(
    roots: &ManagerRoots,
    store: &Store,
    game_id: &str,
    installation: &Path,
    appdata: Option<&Path>,
) -> Result<OwnershipScan> {
    let selection = ModuleSelection::resolve(roots, game_id)?;
    scan_inner_selected(&selection, store, installation, appdata)
}

fn scan_inner_selected(
    selection: &ModuleSelection,
    store: &Store,
    installation: &Path,
    appdata: Option<&Path>,
) -> Result<OwnershipScan> {
    let game = crate::discovery::validate_installation_for(selection, installation)?;
    let installed = store.installed(&game)?;
    let health = content_health(selection, store, &game, appdata)?;
    let content = health.as_ref().and_then(|health| health.root.as_deref());
    let mut report = crate::game_modules::policy::scan(selection, &game, content, 20_000)?;
    if report.content_root.is_none() {
        report.content_root = health.as_ref().map(|health| health.path.clone());
    }
    let content_unavailable = match health.as_ref().map(|health| health.status) {
        Some(ContentRootStatus::Missing) | None => IntegrityStatus::Missing,
        Some(_) => IntegrityStatus::Unsafe,
    };
    let roots = FileRoots {
        game: &game,
        content,
        content_unavailable,
    };
    let (owned_files, directory_roots) = integrity::owned_file_checks(store, &roots, installed);
    report.owned_files.extend(owned_files);
    report.owned_files.sort_by(|a, b| {
        a.root
            .order()
            .cmp(&b.root.order())
            .then(a.relative_path.cmp(&b.relative_path))
            .then(a.package_id.cmp(&b.package_id))
    });
    let records: Vec<RecordedEntry<'_, _>> = report
        .owned_files
        .iter()
        .map(|owned| RecordedEntry {
            record: owned,
            root: owned.root,
            relative_path: &owned.relative_path,
            status: owned.status,
        })
        .collect();
    attribute(
        &mut report.mods,
        &records,
        &game,
        content,
        |detected, owned| {
            detected.managed = true;
            detected.package_id = Some(owned.package_id.clone());
            detected.integrity = Some(owned.status);
        },
    );
    for detected in &mut report.mods {
        if detected.managed || detected.root != ScanRoot::Game {
            continue;
        }
        let relative = detected.relative_path.to_string_lossy().replace('\\', "/");
        let candidate = directory_roots.iter().find(|check| {
            let root = &check.root;
            if check.status != IntegrityStatus::Present
                || !crate::transactions::directory_candidate_key(&relative).starts_with(&format!(
                    "{}/",
                    crate::transactions::directory_candidate_key(root)
                ))
            {
                return false;
            }
            // Folded names are candidates, not proof: NTFS may distinguish
            // Unicode lookalikes even when Rust's lowercase mapping does not.
            let prefix = relative
                .split('/')
                .take(root.split('/').count())
                .collect::<Vec<_>>()
                .join("/");
            same_file::is_same_file(game.join(root), game.join(prefix)).unwrap_or(false)
        });
        if let Some(check) = candidate {
            if integrity::checked_path(&game, &relative, false).0 == PathState::Present {
                detected.managed = true;
                detected.package_id = Some(check.package_id.clone());
                detected.integrity = Some(IntegrityStatus::Present);
            }
        }
    }
    folders::attribute(&mut report.mods, &report.owned_files, &game, content);
    let generated = generated::checks(store, &game, &roots)?;
    generated::apply(&mut report, &generated, &game, content);
    Ok(OwnershipScan {
        report,
        health,
        generated,
    })
}

struct RecordedEntry<'a, T> {
    record: &'a T,
    root: ScanRoot,
    relative_path: &'a str,
    status: IntegrityStatus,
}

fn attribute<T>(
    mods: &mut [DetectedMod],
    records: &[RecordedEntry<'_, T>],
    game: &Path,
    content: Option<&Path>,
    mut mark: impl FnMut(&mut DetectedMod, &T),
) {
    let mut matched: HashMap<(ScanRoot, String), Vec<usize>> = HashMap::new();
    for (index, record) in records.iter().enumerate() {
        matched
            .entry((record.root, ownership_key(record.relative_path)))
            .or_default()
            .push(index);
    }

    let mut candidates = vec![Vec::<usize>::new(); records.len()];
    for (detected_index, detected) in mods.iter().enumerate() {
        if detected.managed {
            continue;
        }
        let relative = detected.relative_path.to_string_lossy().replace('\\', "/");
        let Some(indices) = matched.get(&(detected.root, ownership_key(&relative))) else {
            continue;
        };
        let Some(base) = scan_root_path(detected.root, game, content) else {
            continue;
        };
        for &record_index in indices {
            let record = &records[record_index];
            if matches!(
                record.status,
                IntegrityStatus::Missing | IntegrityStatus::Unsafe
            ) {
                continue;
            }
            if record.status == IntegrityStatus::Unreadable {
                if relative == record.relative_path {
                    candidates[record_index].push(detected_index);
                }
            } else if same_file::is_same_file(
                base.join(record.relative_path),
                base.join(&detected.relative_path),
            )
            .unwrap_or(false)
            {
                candidates[record_index].push(detected_index);
            }
        }
    }

    for (record_index, entries) in candidates.iter().enumerate() {
        let record = &records[record_index];
        let exact = entries.iter().copied().find(|&index| {
            mods[index]
                .relative_path
                .to_string_lossy()
                .replace('\\', "/")
                == record.relative_path
        });
        let selected = exact.or_else(|| (entries.len() == 1).then(|| entries[0]));
        if let Some(detected_index) = selected {
            let detected = &mut mods[detected_index];
            if detected.managed {
                continue;
            }
            mark(detected, record.record);
        }
    }
}

fn scan_root_path<'a>(
    root: ScanRoot,
    game: &'a Path,
    content: Option<&'a Path>,
) -> Option<&'a Path> {
    match root {
        ScanRoot::Game => Some(game),
        ScanRoot::Content => content,
    }
}

fn content_health(
    selection: &ModuleSelection,
    store: &Store,
    game: &Path,
    appdata: Option<&Path>,
) -> Result<Option<ContentRootHealth>> {
    let Some(spec) = content_root_spec(selection)? else {
        return Ok(None);
    };
    let recorded = recorded_root(&store.connection, game, RootKind::Content)?;
    let appdata = match appdata {
        Some(appdata) => Ok(appdata.to_path_buf()),
        None => content_root::appdata_directory(game),
    };
    let appdata = match appdata {
        Ok(appdata) => appdata,
        Err(_) if recorded.is_some() => std::path::PathBuf::new(),
        Err(error) => return Ok(Some(content_root::unresolved(&spec, &error))),
    };
    Ok(Some(content_root::inspect(
        game,
        &spec,
        &appdata,
        recorded.as_deref(),
    )))
}

/// Evaluate the selected game's Lua doctor policy over the reconciled inventory.
pub fn doctor_with_ownership_for(
    roots: &ManagerRoots,
    store: &Store,
    game_id: &str,
    installation: &Path,
) -> Result<DoctorReport> {
    doctor_with_ownership_appdata(roots, store, game_id, installation, None)
}

/// Evaluate diagnostics with an explicit appdata base for the content root.
pub fn doctor_with_ownership_appdata(
    roots: &ManagerRoots,
    store: &Store,
    game_id: &str,
    installation: &Path,
    appdata: Option<&Path>,
) -> Result<DoctorReport> {
    let source_diagnostics = module_source_diagnostics(roots, game_id)?;
    if source_diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == "MODULE_SOURCE_UNTRUSTED")
    {
        let installation = installation.canonicalize()?;
        let created_directories = store.created_directories(&installation)?;
        let profile = profile_health::health(store, &installation)?;
        return Ok(DoctorReport {
            scan: ScanReport {
                incomplete: true,
                scan_issues: vec!["MODULE_SOURCE_UNTRUSTED".into()],
                game_id: game_id.to_owned(),
                installation,
                content_root: None,
                redmod_available: false,
                mods: Vec::new(),
                owned_files: Vec::new(),
                framework_signals: Vec::new(),
            },
            diagnostics: source_diagnostics,
            created_directories,
            profile,
            findings: Vec::new(),
        }
        .with_findings());
    }
    let selection = ModuleSelection::resolve(roots, game_id)?;
    let outcome = scan_inner_selected(&selection, store, installation, appdata)?;
    let mut report = scan::diagnose_checked(&selection, outcome.report)?;
    report
        .diagnostics
        .extend(scan::content_root_diagnostics(outcome.health.as_ref()));
    report
        .diagnostics
        .extend(generated::drift_diagnostics(&outcome.generated));
    let missing = report
        .scan
        .owned_files
        .iter()
        .filter(|file| file.root == ScanRoot::Content && file.status == IntegrityStatus::Missing)
        .count();
    if missing > 0 {
        report.diagnostics.push(Diagnostic {
            code: "CONTENT_ROOT_OWNED_FILE_MISSING".into(),
            severity: "warning".into(),
            message: format!(
                "{missing} manager-owned file(s) are missing from the module content root."
            ),
            action: Some(
                "Restore the original package files from the installation archive, or uninstall \
                 the package, then run `modn doctor` again."
                    .into(),
            ),
        });
    }
    report.diagnostics.extend(source_diagnostics);
    report.created_directories = store.created_directories(installation)?;
    report.profile = profile_health::health(store, installation)?;
    Ok(report.with_findings())
}

fn module_source_diagnostics(roots: &ManagerRoots, game_id: &str) -> Result<Vec<Diagnostic>> {
    let buckets = BucketStore::new(roots);
    let mut diagnostics = Vec::new();
    if let Some(release) = ModuleRegistry::new(roots).active(game_id)? {
        let decision = buckets.module_source_trust(&release.source)?;
        if let Some(remedy) = decision.remedy() {
            let bucket = remedy.bucket();
            diagnostics.push(Diagnostic {
                code: "MODULE_SOURCE_UNTRUSTED".into(),
                severity: "warning".into(),
                message: format!(
                    "game module {game_id} comes from bucket {bucket}, which is not a trusted module source."
                ),
                action: Some(format!(
                    "Run `{}` to trust it again, or `{}` to remove the module.",
                    remedy.trust_modules_command(),
                    remedy.remove_module_command(game_id)
                )),
            });
        }
    }
    for hidden in hidden_modules(roots, game_id)? {
        diagnostics.push(Diagnostic {
            code: "MODULE_HIDDEN_BY_OFFICIAL".into(),
            severity: "info".into(),
            message: format!(
                "bucket {} provides game module {game_id} version {}, but the official main bucket takes priority.",
                hidden.bucket, hidden.version
            ),
            action: Some(format!(
                "Use the official module, or remove the third-party module from bucket {}.",
                hidden.bucket
            )),
        });
    }
    Ok(diagnostics)
}
