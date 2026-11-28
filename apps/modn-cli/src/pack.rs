//! `modn pack`: export the catalog packages of an installation as a pack
//! lockfile, and import a pack lockfile as one stack.

mod import;

use crate::commands::InstallArgs;
use crate::progress::Progress;
use crate::state_access::{InstallationAccess, ManagerState};
use anyhow::{bail, Context, Result};
use clap::Subcommand;
use modn_core::buckets::{Pack, PackPackage};
use modn_core::manager_roots::ManagerRoots;
use serde_json::json;
use std::path::PathBuf;

#[derive(Subcommand)]
pub(super) enum PackCommand {
    /// Write a pack lockfile of the catalog packages in an installation.
    Export {
        #[arg(long)]
        path: Option<PathBuf>,
        /// Write the pack to this file instead of standard output.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Install the packages of a pack lockfile in one transaction.
    Import {
        /// The pack lockfile, given as the target.
        #[command(flatten)]
        args: InstallArgs,
    },
}

pub(super) fn run(
    command: PackCommand,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    match command {
        PackCommand::Export { path, output } => export(path, output, roots, requested, json),
        PackCommand::Import { args } => import::run(args, roots, requested, json, progress),
    }
}

fn export(
    path: Option<PathBuf>,
    output: Option<PathBuf>,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
) -> Result<()> {
    let selected = ManagerState::load(roots)?
        .for_installation(roots, path, requested)?
        .open(InstallationAccess::Preview)?;
    let Some(store) = selected.store else {
        bail!("no managed packages: this installation has no manager state");
    };
    let mut packages = Vec::new();
    let mut left_out = Vec::new();
    for package in store.installed(&selected.root)? {
        match (&package.catalog, &package.version) {
            (Some(catalog), Some(version)) if catalog.game_id == selected.game_id => {
                packages.push(PackPackage::new(
                    catalog.bucket.clone(),
                    catalog.mod_id.clone(),
                    version.clone(),
                    package.archive_blake3.clone(),
                ));
            }
            _ => left_out.push(package.id.clone()),
        }
    }
    if packages.is_empty() {
        bail!("no catalog packages to export from this installation");
    }
    let pack = Pack::new(selected.game_id, packages)?;
    let text = pack.to_json()?;
    match &output {
        Some(file) => std::fs::write(file, &text)
            .with_context(|| format!("write the pack lockfile {}", file.display()))?,
        None if !json => print!("{text}"),
        None => {}
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "pack": pack,
                "output": output,
                "left_out": left_out,
            }))?
        );
    } else {
        for id in &left_out {
            eprintln!("note: {id} has no catalog release, so the pack leaves it out");
        }
        if let Some(file) = &output {
            eprintln!(
                "Wrote {} packages to {}",
                pack.packages.len(),
                file.display()
            );
        }
    }
    Ok(())
}
