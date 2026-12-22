use crate::catalog_install;
use crate::commands::InstallArgs;
use crate::modules::content_root_appdata;
use crate::progress::Progress;
use crate::state_access::{InstallationAccess, ManagerState, SelectedState};
use anyhow::{bail, Context, Result};
use modn_core::buckets::PackageSource;
use modn_core::error::{coded, ErrorCode};
use modn_core::fomod::{Choice, Selections};
use modn_core::history::{HistoryContext, StandalonePackage};
use modn_core::manager_roots::ManagerRoots;
use modn_core::plan_document::{PlanDocument, ReviewIdentity};
use modn_core::planning::{preview, preview_fomod_install, InstallPlan, PlanRequest};
use modn_core::transactions::NexusProvenance;
use std::path::{Path, PathBuf};

mod direct;

fn is_direct_target(target: &str) -> bool {
    target
        .get(..6)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("nxm://"))
}

fn is_standalone_archive(args: &InstallArgs) -> bool {
    let source = Path::new(&args.target);
    let archive_extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["zip", "7z", "jar"].contains(&extension.to_ascii_lowercase().as_str())
        });
    let explicit_path =
        source.is_absolute() || args.target.starts_with('.') || args.target.contains('\\');
    archive_extension || (args.file.is_empty() && explicit_path && source.is_file())
}

pub(super) fn run(
    args: &InstallArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    progress.begin()?;
    if is_direct_target(&args.target) {
        return direct::run(args, roots, requested, json, progress);
    }
    if args.download && !args.dry_run {
        bail!("--download only prepares a --dry-run; an install downloads what it needs");
    }
    if !is_standalone_archive(args) {
        if args.review.is_some() {
            bail!("--review applies only to standalone archives, not cataloged mods");
        }
        if args.fomod.is_some() {
            bail!("--fomod applies only to standalone archives, not cataloged mods");
        }
        return catalog_install::run(args, roots, requested, json, progress);
    }
    if !args.file.is_empty() {
        bail!("--file applies only to cataloged mods, not standalone archives");
    }
    if args.download {
        bail!("--download applies only to cataloged mods, not standalone archives");
    }
    install_local_archive(args, roots, requested, json, progress)
}

fn install_local_archive(
    args: &InstallArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    let access = if args.dry_run {
        InstallationAccess::ArchivePreview
    } else {
        InstallationAccess::ArchiveInstall { approved: args.yes }
    };
    let mut selected = ManagerState::load(roots)?
        .for_installation(roots, args.path.clone(), requested)?
        .open(access)?;
    if let Some(store) = selected.store.as_mut() {
        store.set_control(progress.control().clone());
    }
    let archive = PathBuf::from(&args.target);
    install_reviewed_archive(args, roots, json, selected, &archive, ArchiveInput::Local)
}

enum ArchiveInput<'provenance> {
    Local,
    Nexus(&'provenance NexusProvenance),
}

fn install_reviewed_archive(
    args: &InstallArgs,
    roots: &ManagerRoots,
    json: bool,
    selected: SelectedState,
    archive: &Path,
    input: ArchiveInput<'_>,
) -> Result<()> {
    let SelectedState {
        mut store,
        game_id,
        root: game,
    } = selected;
    let appdata = content_root_appdata(roots, &game_id)?;
    let (report, choices) = if let Some(selections) = &args.fomod {
        let preview = preview_fomod_install(
            store.as_ref(),
            roots,
            &game_id,
            &game,
            archive,
            &read_selections(selections.as_deref())?,
            appdata.as_deref(),
        )?;
        (preview.plan, Some(preview.choices))
    } else {
        (
            preview(
                &PlanRequest::new(roots, &game_id, &game, archive)
                    .with_store(store.as_ref())
                    .with_appdata(appdata.as_deref())
                    .with_approved(&args.allow_executable),
            )?,
            None,
        )
    };
    if args.dry_run {
        let document = PlanDocument::new(report)?;
        print_dry_run(&document, choices.as_deref(), json)?;
        return Ok(());
    }
    if let Some(review) = &args.review {
        ensure_reviewed(review, &report)?;
    }
    let (standalone, nexus) = match input {
        ArchiveInput::Local => (local_standalone(archive)?, None),
        ArchiveInput::Nexus(provenance) => (nexus_standalone(provenance), Some(provenance)),
    };
    let history = HistoryContext::new(game_id, game.clone()).with_standalone(standalone);
    let store = store
        .as_mut()
        .expect("approved installation opens writable state");
    store.set_history_context(history);
    let package = match nexus {
        None => store.install_operations_zip_with_permissions(
            &game,
            archive,
            &report,
            &args.allow_executable,
        )?,
        Some(provenance) => store.install_operations_zip_with_nexus(
            &game,
            archive,
            &report,
            provenance,
            &args.allow_executable,
        )?,
    };
    let operation_id = store.committed_operation_id().map(str::to_owned);
    if json {
        let mut result = serde_json::to_value(&package)?;
        if let Some(operation_id) = operation_id {
            result["operation_id"] = serde_json::Value::String(operation_id);
        }
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        println!(
            "Installed {} ({} owned files)",
            package.id,
            package.files.len()
        );
    }
    Ok(())
}

fn local_standalone(archive: &Path) -> Result<StandalonePackage> {
    let filename = archive
        .file_name()
        .and_then(|name| name.to_str())
        .context("archive filename must be UTF-8")?
        .to_owned();
    let mod_id = archive
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("archive")
        .to_owned();
    Ok(StandalonePackage::new(
        mod_id,
        PackageSource::Manual { filename },
    ))
}

fn nexus_standalone(provenance: &NexusProvenance) -> StandalonePackage {
    let mod_id = Path::new(&provenance.file_name)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("nexus-mod")
        .to_owned();
    let mut standalone = StandalonePackage::new(
        mod_id,
        PackageSource::Nexus {
            game_domain: provenance.game_domain.clone(),
            mod_id: provenance.mod_id,
            file_id: provenance.file_id,
            file_name: provenance.file_name.clone(),
        },
    );
    standalone.version = provenance.upstream_version.clone();
    standalone
}

fn print_dry_run(document: &PlanDocument, choices: Option<&[Choice]>, json: bool) -> Result<()> {
    if json {
        let mut value = serde_json::to_value(document)?;
        if let Some(choices) = choices {
            value["fomod_choices"] = serde_json::to_value(choices)?;
        }
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    let report = document.plan();
    println!("Dry run: {} (metadata only)", report.status);
    println!("review identity: {}", document.review_identity());
    print_choices(choices.unwrap_or_default());
    for entry in &report.overrides {
        println!(
            "replaces {} at {}",
            entry.replaced_package, entry.destination
        );
    }
    for file in &report.operations {
        println!("{} => {}", file.source, file.destination);
    }
    for issue in &report.blockers {
        println!("BLOCKER {}: {}", issue.code, issue.message);
    }
    Ok(())
}

/// Read FOMOD selections; without a file, take the installer defaults.
fn read_selections(path: Option<&Path>) -> Result<Selections> {
    let Some(path) = path else {
        return Ok(Selections::default());
    };
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read FOMOD selections {}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| {
        coded(
            ErrorCode::InvalidArguments,
            format!("invalid FOMOD selections {}: {error}", path.display()),
        )
    })
}

fn print_choices(choices: &[Choice]) {
    for choice in choices {
        let plugins = if choice.plugins.is_empty() {
            "(none)".to_owned()
        } else {
            choice.plugins.join(", ")
        };
        println!("fomod {} / {}: {plugins}", choice.step, choice.group);
    }
}

/// Refuse the install when the fresh plan no longer has the reviewed identity.
fn ensure_reviewed(review: &str, report: &InstallPlan) -> Result<()> {
    let reviewed: ReviewIdentity = review
        .parse()
        .map_err(|message: String| coded(ErrorCode::PlanStale, message))?;
    if ReviewIdentity::of(report)? != reviewed {
        return Err(coded(
            ErrorCode::PlanStale,
            "the installation plan changed since review; run --dry-run again",
        ));
    }
    Ok(())
}
