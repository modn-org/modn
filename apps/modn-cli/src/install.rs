use crate::catalog_install;
use crate::commands::InstallArgs;
use crate::modules::content_root_appdata;
use crate::progress::Progress;
use crate::state_access::{InstallationAccess, ManagerState};
use anyhow::{bail, Context, Result};
use modn_core::buckets::PackageSource;
use modn_core::error::{coded, ErrorCode};
use modn_core::fomod::{Choice, Selections};
use modn_core::history::{HistoryContext, StandalonePackage};
use modn_core::manager_roots::ManagerRoots;
use modn_core::plan_document::{PlanDocument, ReviewIdentity};
use modn_core::planning::{
    preview_fomod_install, preview_install_zip_with_appdata_permissions,
    preview_install_zip_with_claims, preview_install_zip_with_permissions, InstallPlan,
};
use std::path::{Path, PathBuf};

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
    install_archive(args, roots, requested, json, progress)
}

fn install_archive(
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
    let selected = ManagerState::load(roots)?
        .for_installation(roots, args.path.clone(), requested)?
        .open(access)?;
    let mut store = selected.store;
    if let Some(store) = store.as_mut() {
        store.set_control(progress.control().clone());
    }
    let game_id = selected.game_id;
    let game = selected.root;
    let archive = PathBuf::from(&args.target);
    let appdata = content_root_appdata(roots, &game_id)?;
    let mut choices = None;
    let report = if let Some(selections) = &args.fomod {
        let preview = preview_fomod_install(
            store.as_ref(),
            roots,
            &game_id,
            &game,
            &archive,
            &read_selections(selections.as_deref())?,
            appdata.as_deref(),
        )?;
        choices = Some(preview.choices);
        preview.plan
    } else if let Some(store) = store.as_ref() {
        preview_install_zip_with_claims(
            store,
            roots,
            &game_id,
            &game,
            &archive,
            &args.allow_executable,
            appdata.as_deref(),
        )?
    } else {
        match appdata {
            Some(appdata) => preview_install_zip_with_appdata_permissions(
                roots,
                &game_id,
                &game,
                &archive,
                &args.allow_executable,
                &appdata,
            )?,
            None => preview_install_zip_with_permissions(
                roots,
                &game_id,
                &game,
                &archive,
                &args.allow_executable,
            )?,
        }
    };
    if args.dry_run {
        let document = PlanDocument::new(report)?;
        if json {
            let mut value = serde_json::to_value(&document)?;
            if let Some(choices) = &choices {
                value["fomod_choices"] = serde_json::to_value(choices)?;
            }
            println!("{}", serde_json::to_string_pretty(&value)?);
        } else {
            let report = document.plan();
            println!("Dry run: {} (metadata only)", report.status);
            println!("review identity: {}", document.review_identity());
            print_choices(choices.as_deref().unwrap_or_default());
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
        }
        return Ok(());
    }
    if let Some(review) = &args.review {
        ensure_reviewed(review, &report)?;
    }
    let (package, operation_id) = {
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
        let history = HistoryContext::new(game_id.clone(), game.clone()).with_standalone(
            StandalonePackage::new(mod_id, PackageSource::Manual { filename }),
        );
        let store = store
            .as_mut()
            .expect("approved installation opens writable state");
        store.set_history_context(history);
        let package = store.install_operations_zip_with_permissions(
            &game,
            &archive,
            &report,
            &args.allow_executable,
        )?;
        let operation_id = store.committed_operation_id().map(str::to_owned);
        (package, operation_id)
    };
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
