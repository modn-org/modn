//! `modn pack import`: install the pinned releases of a pack lockfile as one
//! stack: one transaction, newest-first rollback and one undo.

use crate::collections::installed_members;
use crate::commands::InstallArgs;
use crate::progress::Progress;
use anyhow::{bail, Context, Result};
use modn_core::buckets::{
    BucketPackage, BucketSnapshot, BucketStore, Pack, PackPackage, MAX_PACK_BYTES,
};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use std::io::Read;
use std::path::Path;

/// The trust choices of one import.
pub(super) struct Trust {
    pub(super) allow_unsigned: bool,
    pub(super) trust_modules: bool,
    /// The relays that dial a peer ticket.
    pub(super) relays: Vec<String>,
}

pub(super) fn run(
    mut args: InstallArgs,
    trust: Trust,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    progress.begin()?;
    if args.download && !args.dry_run {
        bail!("--download only prepares a --dry-run; an import downloads what it needs");
    }
    if args.review.is_some() {
        bail!("--review applies only to standalone archives, not packs");
    }
    let fetched = match super::remote::reference(&args.target) {
        Some(remote) => Some(super::remote::fetch(
            &remote,
            &trust.relays,
            trust.allow_unsigned,
            roots,
            progress.control(),
        )?),
        None => None,
    };
    let pack = match &fetched {
        Some(fetched) => {
            args.file.extend(fetched.archives.iter().cloned());
            Pack::parse(&fetched.bytes)?
        }
        None => {
            let file = Path::new(&args.target);
            Pack::parse(&read_bounded(file)?)
                .with_context(|| format!("read the pack lockfile {}", file.display()))?
        }
    };
    if let Some(game) = requested.filter(|game| *game != pack.game) {
        bail!("the pack is for game {}, not {game}", pack.game);
    }
    let module = super::module::check(
        &pack,
        &args.target,
        fetched.as_ref().and_then(|fetched| fetched.module.as_ref()),
        trust.trust_modules,
        roots,
    )?;
    let catalog = BucketStore::new(roots).snapshot(Some(&pack.game))?;
    let releases = pack
        .packages
        .iter()
        .map(|entry| release(&catalog, &pack.game, entry))
        .collect::<Result<Vec<_>>>()?;
    if let Some(other) = releases
        .iter()
        .find(|release| release.bucket != releases[0].bucket)
    {
        bail!(
            "this Modn imports a pack from one bucket only, but the pack names {} and {}",
            releases[0].bucket,
            other.bucket
        );
    }
    let ordered = dependency_order(releases)?;
    let members: Vec<&BucketPackage> = ordered.iter().collect();
    let installed = installed_members(&members, &pack.game, args.path.clone(), roots)?;
    let absent: Vec<BucketPackage> = ordered
        .iter()
        .zip(installed)
        .filter(|(_, installed)| !installed)
        .map(|(release, _)| release.clone())
        .collect();
    let Some((selected, companions)) = absent.split_last() else {
        return Err(coded(
            ErrorCode::AlreadyInstalled,
            "every package of the pack is already installed".to_owned(),
        ));
    };
    check_pins(&catalog.install_order_with(companions, selected)?, &absent)?;
    args.companions = companions.to_vec();
    let imported = match &module {
        Some(accepted) if args.dry_run => {
            super::module::note_dry_run(accepted);
            None
        }
        Some(accepted) => super::module::import(accepted, roots)?,
        None => None,
    };
    let installed = crate::catalog_install::install_resolved(
        selected.clone(),
        &catalog,
        &args,
        roots,
        json,
        progress,
    );
    if let (Err(_), Some(imported)) = (&installed, &imported) {
        super::module::roll_back(imported, roots);
    }
    installed
}

fn read_bounded(file: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .with_context(|| format!("open the pack lockfile {}", file.display()))?
        .take(MAX_PACK_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("read the pack lockfile {}", file.display()))?;
    Ok(bytes)
}

/// The bucket release that a pack entry pins. A bucket release without a
/// pin takes the pack pin, so the install verifies the archive against it.
fn release(catalog: &BucketSnapshot, game: &str, entry: &PackPackage) -> Result<BucketPackage> {
    let name = format!("{}/{game}/{}", entry.bucket, entry.mod_id);
    let Ok(releases) = catalog.releases(&entry.bucket, game, &entry.mod_id) else {
        return Err(coded(
            ErrorCode::ModNotFound,
            format!("the pack names {name}, which no bucket publishes"),
        ));
    };
    let Some(mut release) = releases
        .into_iter()
        .find(|release| release.package.version == entry.version)
    else {
        return Err(coded(
            ErrorCode::ModNotFound,
            format!(
                "the pack pins {name} {}, which the bucket does not publish",
                entry.version
            ),
        ));
    };
    match release.package.pin() {
        Some(pin) if pin != entry.blake3 => {
            return Err(coded(
                ErrorCode::DigestMismatch,
                format!(
                    "the pack pins {name} {} to BLAKE3 {}, but the bucket pins {pin}",
                    entry.version, entry.blake3
                ),
            ))
        }
        Some(_) => {}
        None => release.package.blake3 = Some(entry.blake3.clone()),
    }
    Ok(release)
}

/// The releases with each one after the pack releases that it depends on,
/// otherwise in pack order.
fn dependency_order(mut pending: Vec<BucketPackage>) -> Result<Vec<BucketPackage>> {
    let mut ordered: Vec<BucketPackage> = Vec::with_capacity(pending.len());
    while !pending.is_empty() {
        let ready = pending.iter().position(|release| {
            release.package.dependencies.iter().all(|dependency| {
                ordered.iter().any(|done| &done.package.id == dependency)
                    || !pending.iter().any(|other| &other.package.id == dependency)
            })
        });
        let Some(ready) = ready else {
            bail!(
                "the pack releases depend on each other in a cycle: {}",
                pending
                    .iter()
                    .map(|release| release.package.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        };
        ordered.push(pending.remove(ready));
    }
    Ok(ordered)
}

/// Refuse a stack that would install another release of a pack package than
/// the one the pack pins.
fn check_pins(order: &[BucketPackage], absent: &[BucketPackage]) -> Result<()> {
    for planned in order {
        let Some(pinned) = absent
            .iter()
            .find(|release| release.package.id == planned.package.id)
        else {
            continue;
        };
        if planned.package.version != pinned.package.version
            || planned.package.pin() != pinned.package.pin()
        {
            return Err(coded(
                ErrorCode::DigestMismatch,
                format!(
                    "the stack resolves {} {}, but the pack pins {}",
                    planned.package.id, planned.package.version, pinned.package.version
                ),
            ));
        }
    }
    Ok(())
}
