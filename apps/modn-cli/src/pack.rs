//! `modn pack`: export the catalog packages of an installation as a pack
//! lockfile, publish or share it, and import a pack lockfile as one stack.

mod content;
mod github;
mod import;
mod module;
pub(crate) mod peer;
pub(crate) mod publish;
mod remote;
pub(crate) mod share;

use crate::commands::InstallArgs;
use crate::progress::Progress;
use crate::state_access::{InstallationAccess, ManagerState};
use anyhow::{bail, Context, Result};
use clap::Subcommand;
use modn_core::buckets::{Pack, PackPackage, PackageSource};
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
        /// The pack lockfile, `github:<owner>/<repo>@<tag>` or a ticket from
        /// `modn pack share`, given as the target.
        #[command(flatten)]
        args: InstallArgs,
        /// Import an unsigned pack, from `github:` or a peer ticket.
        #[arg(long)]
        allow_unsigned: bool,
        /// Accept the game module of a signed pack, which runs publisher code.
        #[arg(long)]
        trust_modules: bool,
        /// A relay server URL to dial a ticket through instead of the
        /// default relays. Repeat for more relays.
        #[arg(long)]
        relay: Vec<String>,
    },
    /// Sign a pack of this installation and publish it as a GitHub release.
    Publish(publish::PublishArgs),
    /// Serve a pack of this installation from this PC and print a ticket.
    Share(share::ShareArgs),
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
        PackCommand::Import {
            args,
            allow_unsigned,
            trust_modules,
            relay,
        } => {
            let trust = import::Trust {
                allow_unsigned,
                trust_modules,
                relays: relay,
            };
            import::run(args, trust, roots, requested, json, progress)
        }
        PackCommand::Publish(args) => publish::run(&args, roots, requested, json),
        PackCommand::Share(args) => share::run(&args, roots, requested, json),
    }
}

/// The catalog packages of one installation, as pack entries.
struct Installed {
    game: String,
    /// Each pack entry with the source that its install recorded.
    entries: Vec<(PackPackage, Option<PackageSource>)>,
    /// The managed packages without a catalog release.
    left_out: Vec<String>,
}

fn installed(
    path: Option<PathBuf>,
    roots: &ManagerRoots,
    requested: Option<&str>,
) -> Result<Installed> {
    let selected = ManagerState::load(roots)?
        .for_installation(roots, path, requested)?
        .open(InstallationAccess::Preview)?;
    let Some(store) = selected.store else {
        bail!("no managed packages: this installation has no manager state");
    };
    let mut entries = Vec::new();
    let mut left_out = Vec::new();
    for package in store.installed(&selected.root)? {
        match (&package.catalog, &package.version) {
            (Some(catalog), Some(version)) if catalog.game_id == selected.game_id => {
                entries.push((
                    PackPackage::new(
                        catalog.bucket.clone(),
                        catalog.mod_id.clone(),
                        version.clone(),
                        package.archive_blake3.clone(),
                    ),
                    package.source.clone(),
                ));
            }
            _ => left_out.push(package.id.clone()),
        }
    }
    if entries.is_empty() {
        bail!("no catalog packages to export from this installation");
    }
    Ok(Installed {
        game: selected.game_id,
        entries,
        left_out,
    })
}

fn export(
    path: Option<PathBuf>,
    output: Option<PathBuf>,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
) -> Result<()> {
    let Installed {
        game,
        entries,
        left_out,
    } = installed(path, roots, requested)?;
    let packages = entries.into_iter().map(|(entry, _)| entry).collect();
    let pack = Pack::new(game, packages)?;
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
