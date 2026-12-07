//! `modn seed` and `modn serve`: keep redistributable archives available to
//! peers after their HTTP origins are gone.

mod directory;
pub(crate) mod fetch;
mod serve;

use crate::catalog_install;
use crate::download;
use crate::install_consent::can_prompt;
use crate::progress::Progress;
use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use modn_core::acquisition::{CacheUse, SourcePolicy};
use modn_core::buckets::BucketStore;
use modn_core::manager_roots::ManagerRoots;
use modn_core::seeding::{SeedConfig, SeedStore, SeededArchive};
use serde_json::json;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::SystemTime;

pub(crate) use serve::run as serve;

/// What a peer learns from a seeder. Modn shows it before the first seed.
const DISCLOSURE: &str = "\
Seeding shares archives with anyone who asks for them.
- Peers and DHT nodes can see this PC's IP address and its seeding endpoint ID.
- Anyone who knows an archive's BLAKE3 pin can see that this PC seeds it.
- Modn makes no claim of anonymity.
- Modn seeds only archives whose catalog record sets redistributable: true.
- Seeding uses its own endpoint key; downloads from peers use a new key each time.";

#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(crate) struct SeedArgs {
    #[command(subcommand)]
    command: Option<SeedCommand>,
    /// The mod whose release archive to seed, or to stop seeding with --stop.
    #[arg(value_name = "MOD")]
    target: Option<String>,
    /// Stop seeding the archives of MOD and delete their seeded copies.
    #[arg(long, requires = "target")]
    stop: bool,
    /// Seed this archive file instead of the cached or downloaded archive.
    /// It must match the release's BLAKE3 pin.
    #[arg(
        long,
        value_name = "ARCHIVE",
        requires = "target",
        conflicts_with = "stop"
    )]
    file: Option<PathBuf>,
    /// Accept what peers can see and turn seeding on without a prompt.
    #[arg(long)]
    yes: bool,
}

#[derive(Subcommand)]
enum SeedCommand {
    /// List the seeded archives, their sizes and their last uploads.
    List,
    /// Show the seed settings, or change them.
    Config {
        /// Turn seeding off, or on again after the disclosure was accepted.
        #[arg(long)]
        enabled: Option<bool>,
        /// The upload limit in bytes per second; 0 removes the limit.
        #[arg(long, value_name = "BYTES")]
        max_upload_rate: Option<u64>,
        /// Days that a seeded archive stays after its last upload; 0 keeps it
        /// until you stop it.
        #[arg(long, value_name = "DAYS")]
        retain_days: Option<u32>,
        /// The most bytes that seeded archives may use; 0 removes the limit.
        #[arg(long, value_name = "BYTES")]
        quota: Option<u64>,
    },
}

pub(crate) fn run(
    args: &SeedArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    let seeds = SeedStore::new(roots);
    match (&args.command, &args.target) {
        (Some(SeedCommand::List), _) => list(&seeds, json),
        (
            Some(SeedCommand::Config {
                enabled,
                max_upload_rate,
                retain_days,
                quota,
            }),
            _,
        ) => {
            let mut config = seeds.config()?;
            if *enabled == Some(true) && !config.disclosure_accepted {
                bail!(
                    "turn seeding on with `modn seed <mod>`, which first shows what peers can see"
                );
            }
            if let Some(enabled) = enabled {
                config.enabled = *enabled;
            }
            if let Some(rate) = max_upload_rate {
                config.max_upload_rate = (*rate > 0).then_some(*rate);
            }
            if let Some(days) = retain_days {
                config.retain_days = (*days > 0).then_some(*days);
            }
            if let Some(quota) = quota {
                config.quota = (*quota > 0).then_some(*quota);
            }
            seeds.save_config(&config)?;
            print_config(&config, json)
        }
        (None, Some(target)) if args.stop => stop(&seeds, target, json),
        (None, Some(target)) => seed(&seeds, target, args, roots, requested, json, progress),
        (None, None) => bail!("name a mod to seed, or use `modn seed list`"),
    }
}

fn seed(
    seeds: &SeedStore,
    target: &str,
    args: &SeedArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    let mut config = seeds.config()?;
    if !config.disclosure_accepted {
        confirm_disclosure(args.yes, json)?;
        config.disclosure_accepted = true;
        seeds.save_config(&config)?;
    }
    let catalog = BucketStore::new(roots).snapshot(requested)?;
    let release = catalog_install::resolve(target, &catalog, json)?;
    let archive = match &args.file {
        Some(file) => file.clone(),
        None => {
            let text = !json && !progress.enabled();
            let mut report = io::stderr();
            let resolver = download::resolver(&[], text, &mut report);
            let acquired = roots.archive_cache().acquire_release(
                &release,
                CacheUse::Reuse,
                download::transport(),
                SourcePolicy::default(),
                &resolver,
                progress.control(),
            )?;
            acquired.path
        }
    };
    let entry = seeds.add(&release, &archive, SystemTime::now())?;
    if !config.enabled {
        config.enabled = true;
        seeds.save_config(&config)?;
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "seeded": entry }))?
        );
    } else {
        println!(
            "Seeding {} {} ({} bytes, BLAKE3 {}).",
            entry.reference, entry.version, entry.size, entry.blake3
        );
        println!("Run `modn serve` to serve it to peers.");
    }
    Ok(())
}

fn confirm_disclosure(yes: bool, json: bool) -> Result<()> {
    if yes {
        if !json {
            eprintln!("{DISCLOSURE}");
        }
        return Ok(());
    }
    if !can_prompt(json) {
        bail!("{DISCLOSURE}\nSeeding is off. Run again with --yes to accept this and turn seeding on.");
    }
    eprintln!("{DISCLOSURE}");
    eprint!("Turn seeding on? [y/N] ");
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin()
        .lock()
        .read_line(&mut answer)
        .context("read the answer")?;
    if !matches!(answer.trim(), "y" | "Y" | "yes") {
        bail!("cancelled: seeding stays off");
    }
    Ok(())
}

fn stop(seeds: &SeedStore, target: &str, json: bool) -> Result<()> {
    let removed = seeds.stop(target)?;
    if removed.is_empty() {
        bail!("{target} is not seeded; see `modn seed list`");
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "stopped": removed }))?
        );
    } else {
        for entry in &removed {
            println!("Stopped seeding {} {}.", entry.reference, entry.version);
        }
    }
    Ok(())
}

fn list(seeds: &SeedStore, json: bool) -> Result<()> {
    let removed = seeds.prune(SystemTime::now())?;
    let entries = seeds.list()?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "enabled": seeds.config()?.enabled,
                "seeds": entries,
                "expired": removed,
            }))?
        );
        return Ok(());
    }
    for entry in &removed {
        println!(
            "Retention ended for {} {}; its seeded copy was deleted.",
            entry.reference, entry.version
        );
    }
    for entry in &entries {
        println!("{}", describe(entry));
    }
    let bytes: u64 = entries.iter().map(|entry| entry.size).sum();
    println!("Total: {} archive(s), {bytes} bytes", entries.len());
    Ok(())
}

fn describe(entry: &SeededArchive) -> String {
    let last = entry.last_upload.map_or_else(
        || "never uploaded".to_owned(),
        |time| format!("last upload {time}"),
    );
    format!(
        "{} {} {} bytes, {last}",
        entry.reference, entry.version, entry.size
    )
}

fn print_config(config: &SeedConfig, json: bool) -> Result<()> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "seed": config }))?
        );
        return Ok(());
    }
    let limit = |value: Option<u64>| value.map_or_else(|| "none".to_owned(), |v| v.to_string());
    println!("seed.enabled = {}", config.enabled);
    println!("seed.disclosure_accepted = {}", config.disclosure_accepted);
    println!("seed.max_upload_rate = {}", limit(config.max_upload_rate));
    println!(
        "seed.retain_days = {}",
        limit(config.retain_days.map(u64::from))
    );
    println!("seed.quota = {}", limit(config.quota));
    Ok(())
}
