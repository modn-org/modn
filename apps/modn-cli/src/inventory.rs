use crate::modules::content_root_appdata;
use crate::state_access::{InstallationAccess, ManagerState};
use anyhow::Result;
use modn_core::inventory::clusters::{unmanaged_clusters, FileCluster};
use modn_core::inventory::{doctor_with_ownership_for, scan_with_ownership_for};
use modn_core::manager_roots::ManagerRoots;
use modn_core::path_text;
use modn_core::planning::{adoption_candidates, AdoptionCandidate, CandidateSource};
use modn_core::scan::{IntegrityStatus, ScanRoot};
use modn_core::state::Store;
use std::path::PathBuf;

fn selected_store(
    roots: &ManagerRoots,
    path: Option<PathBuf>,
    requested: Option<&str>,
) -> Result<(Store, String, PathBuf)> {
    let selected = ManagerState::load(roots)?
        .for_installation(roots, path, requested)?
        .open(InstallationAccess::ArchivePreview)?;
    let store = match selected.store {
        Some(store) => store,
        None => Store::open_empty_in_memory(roots.profile())?,
    };
    Ok((store, selected.game_id, selected.root))
}

#[derive(clap::Args)]
pub(super) struct ScanArgs {
    #[arg(long)]
    path: Option<PathBuf>,
    /// Match unmanaged files against this archive for adoption; repeat
    /// for more archives.
    #[arg(long = "match", value_name = "ARCHIVE")]
    archives: Vec<PathBuf>,
    /// Match unmanaged files against every verified cache entry of the game.
    #[arg(long)]
    match_cache: bool,
    /// Fetch this catalog release into the verified cache and match it;
    /// repeat for more releases.
    #[arg(long = "match-catalog", value_name = "MOD")]
    catalog: Vec<String>,
    /// Group unmanaged files that were probably installed together.
    #[arg(long)]
    cluster: bool,
}

pub(super) fn scan(
    args: ScanArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
) -> Result<()> {
    let ScanArgs {
        path,
        archives,
        match_cache,
        catalog,
        cluster,
    } = args;
    let (store, game_id, path) = selected_store(roots, path, requested)?;
    let report = scan_with_ownership_for(roots, &store, &game_id, &path)?;
    let clusters = cluster.then(|| unmanaged_clusters(&report));
    if report.incomplete {
        eprintln!("warning: modn scan incomplete (see doctor diagnostics)");
    }
    let candidates = if archives.is_empty() && !match_cache && catalog.is_empty() {
        None
    } else {
        let mut sources: Vec<CandidateSource> = archives
            .iter()
            .cloned()
            .map(CandidateSource::archive)
            .collect();
        sources.extend(crate::catalog_match::catalog_sources(
            roots, &game_id, &catalog, json,
        )?);
        if match_cache {
            for entry in roots.archive_cache().entries(None)? {
                if entry.game_id == game_id && !entry.retired {
                    sources.push(CandidateSource::cached(
                        entry.path,
                        entry.mod_id,
                        entry.version,
                    ));
                }
            }
        }
        let appdata = content_root_appdata(roots, &game_id, &path)?;
        Some(adoption_candidates(
            &store,
            roots,
            &game_id,
            &path,
            &sources,
            appdata.as_deref(),
        )?)
    };
    if json {
        let mut value = serde_json::to_value(&report)?;
        if let Some(candidates) = &candidates {
            value["adoption_candidates"] = serde_json::to_value(candidates)?;
        }
        if let Some(clusters) = &clusters {
            value["clusters"] = serde_json::to_value(clusters)?;
        }
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    println!("{}: {}", game_id, path_text::display(&report.installation));
    if let Some(content_root) = &report.content_root {
        println!("Content root: {}", path_text::display(content_root));
    }
    println!("REDmod executable present: {}", report.redmod_available);
    for entry in report.mods {
        let root = if entry.root == ScanRoot::Content {
            "content "
        } else {
            ""
        };
        println!(
            "{root}{}: {} [{}{}]",
            entry.kind,
            entry.relative_path.display(),
            if entry.managed {
                "managed"
            } else if entry.generated {
                "generated"
            } else {
                "unmanaged"
            },
            entry
                .integrity
                .map(|status| format!(", {status}"))
                .unwrap_or_default()
        );
    }
    for file in report.owned_files {
        if file.status != IntegrityStatus::Intact {
            let path = if file.root == ScanRoot::Content {
                format!("content/{}", file.relative_path)
            } else {
                file.relative_path
            };
            println!("OWNED {}: {} ({})", file.status, path, file.package_id);
        }
    }
    for signal in report.framework_signals {
        let root = if signal.root == ScanRoot::Content {
            "content "
        } else {
            ""
        };
        println!(
            "{root}FRAMEWORK SIGNAL {}: {}",
            signal.name, signal.relative_path
        );
    }
    print_candidates(candidates.as_deref().unwrap_or_default());
    print_clusters(clusters.as_deref().unwrap_or_default());
    Ok(())
}

fn label(value: impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn print_candidates(candidates: &[AdoptionCandidate]) {
    for candidate in candidates {
        let release = match (&candidate.mod_id, &candidate.version) {
            (Some(mod_id), Some(version)) => format!(" ({mod_id} {version})"),
            _ => String::new(),
        };
        println!(
            "CANDIDATE {} {}/{}: {}{release}",
            label(candidate.confidence),
            candidate.matched,
            candidate.total,
            candidate.archive.display()
        );
        for file in &candidate.files {
            println!("  {}: {}", label(file.evidence), file.destination);
        }
        for issue in &candidate.blockers {
            println!("  BLOCKER {}: {}", issue.code, issue.message);
        }
    }
}

pub(super) fn doctor(
    path: Option<PathBuf>,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
) -> Result<()> {
    let (store, game_id, path) = selected_store(roots, path, requested)?;
    let report = doctor_with_ownership_for(roots, &store, &game_id, &path)?;
    let log = modn_cli_protocol::diagnostics_log::path(roots.profile());
    if json {
        let mut value = serde_json::to_value(&report)?;
        value["log"] = serde_json::Value::String(log.display().to_string());
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    println!(
        "{}: {}",
        game_id,
        path_text::display(&report.scan.installation)
    );
    println!(
        "REDmod executable present: {}",
        report.scan.redmod_available
    );
    println!(
        "Detected unmanaged entries: {}",
        report.scan.unmanaged_entries().count()
    );
    println!("Owned files checked: {}", report.scan.owned_files.len());
    println!("Folders Modn created: {}", report.created_directories.len());
    if let Some(profile) = &report.profile {
        println!(
            "Profile: {} ({} packages, {} overlapping files, {})",
            profile.name,
            profile.packages,
            profile.overlapping_files,
            if profile.consistent {
                "consistent"
            } else {
                "inconsistent"
            }
        );
        for issue in &profile.issues {
            let place = if issue.path.is_empty() {
                issue.package.clone()
            } else {
                format!("{} ({})", issue.path, issue.package)
            };
            println!("profile issue {}: {place} {}", issue.kind, issue.detail);
            println!("  Next: {}", issue.advice);
        }
    }
    for entry in report.scan.unmanaged_entries() {
        let root = if entry.root == ScanRoot::Content {
            "content "
        } else {
            ""
        };
        println!(
            "UNMANAGED {root}{}: {}",
            entry.kind,
            entry.relative_path.display()
        );
    }
    println!("Diagnostics log: {}", log.display());
    for diagnostic in report.diagnostics {
        println!(
            "{} [{}]: {}",
            diagnostic.severity, diagnostic.code, diagnostic.message
        );
        if let Some(action) = diagnostic.action {
            println!("  Next: {action}");
        }
    }
    Ok(())
}

fn print_clusters(clusters: &[FileCluster]) {
    for (index, cluster) in clusters.iter().enumerate() {
        println!(
            "CLUSTER {}: {} files, {} bytes in {}",
            index + 1,
            cluster.files.len(),
            cluster.bytes,
            cluster.folders.join(", ")
        );
        for file in &cluster.files {
            println!("  {}", file.relative_path);
        }
    }
}
