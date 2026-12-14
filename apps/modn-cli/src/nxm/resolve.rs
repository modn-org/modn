//! `modn nxm resolve`: match a Nexus Mods link to catalog releases (#247).
//!
//! A link with no catalog release still resolves: it reports an empty
//! `matches` list and the game whose module declares the link's Nexus
//! domain, when exactly one does. The output never names the link's key
//! or expiry.

use super::{games_for_domain, parse};
use anyhow::{Context, Result};
use clap::Subcommand;
use modn_core::buckets::{BucketPackage, BucketStore, PackageSource};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Subcommand)]
pub(crate) enum NxmCommand {
    /// Validate one `nxm://` link and list the catalog releases it downloads.
    /// Modn never prints the link's key or expiry.
    Resolve {
        /// The "Mod Manager Download" link from Nexus Mods.
        link: String,
    },
}

/// One catalog release whose Nexus source names the linked file.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Release {
    /// The qualified `bucket/game/mod` selector to install.
    selector: String,
    bucket: String,
    game: String,
    #[serde(rename = "mod")]
    mod_id: String,
    version: String,
    /// Whether this is the bucket's current release, which `modn install` installs.
    current: bool,
}

#[derive(Serialize)]
struct Resolution {
    game_domain: String,
    mod_id: u64,
    file_id: u64,
    game: Option<String>,
    matches: Vec<Release>,
}

pub(crate) fn run(command: &NxmCommand, roots: &ManagerRoots, json: bool) -> Result<()> {
    let NxmCommand::Resolve { link } = command;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before the Unix epoch")?
        .as_secs();
    let link = parse(link, now).map_err(|error| {
        coded(
            ErrorCode::InvalidArguments,
            format!("invalid nxm link: {error:#}"),
        )
    })?;
    let (domain, mod_id, file_id) = (link.file.0.as_str(), link.file.1, link.file.2);
    let snapshot = BucketStore::new(roots).snapshot(None)?;
    let matches = matching(
        snapshot.packages(),
        snapshot.all_releases(),
        (domain, mod_id, file_id),
    );
    let declared = games_for_domain(roots, domain)?;
    let resolution = Resolution {
        game_domain: domain.to_owned(),
        mod_id,
        file_id,
        game: matched_game(&declared, &matches),
        matches,
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&resolution)?);
    } else if resolution.matches.is_empty() {
        println!("no catalog release for Nexus mod {mod_id} file {file_id} of {domain}");
        match &resolution.game {
            Some(game) => println!("game: {game}"),
            None => println!("game: unknown"),
        }
    } else {
        for release in &resolution.matches {
            let state = if release.current {
                "current"
            } else {
                "older release"
            };
            println!("{} {} ({state})", release.selector, release.version);
        }
    }
    Ok(())
}

fn matched_game(declared: &[String], matches: &[Release]) -> Option<String> {
    if let [game] = declared {
        return Some(game.clone());
    }
    let mut games: Vec<&str> = matches
        .iter()
        .map(|release| release.game.as_str())
        .collect();
    games.sort();
    games.dedup();
    match games.as_slice() {
        [game] => Some((*game).to_owned()),
        _ => None,
    }
}

/// Releases with a Nexus source for `file`, current releases first.
fn matching<'a>(
    current: &[BucketPackage],
    releases: impl Iterator<Item = &'a BucketPackage>,
    file: (&str, u64, u64),
) -> Vec<Release> {
    let is_current = |release: &BucketPackage| {
        current.iter().any(|other| {
            other.bucket == release.bucket
                && other.package.game == release.package.game
                && other.package.id == release.package.id
                && other.package.version == release.package.version
        })
    };
    let mut found: Vec<Release> = releases
        .filter(|release| {
            release.package.sources.iter().any(|source| {
                matches!(source, PackageSource::Nexus { game_domain, mod_id, file_id, .. }
                    if (game_domain.as_str(), *mod_id, *file_id) == file)
            })
        })
        .map(|release| Release {
            selector: format!(
                "{}/{}/{}",
                release.bucket, release.package.game, release.package.id
            ),
            bucket: release.bucket.clone(),
            game: release.package.game.clone(),
            mod_id: release.package.id.clone(),
            version: release.package.version.clone(),
            current: is_current(release),
        })
        .collect();
    found.sort_by(|a, b| {
        (!a.current, &a.selector, &a.version).cmp(&(!b.current, &b.selector, &b.version))
    });
    found.dedup();
    found
}
