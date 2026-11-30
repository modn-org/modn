//! The game module of a published pack: checked before the import, imported
//! into the module registry only after an explicit trust acknowledgement,
//! and rolled back when the package install fails.

use anyhow::{Context, Result};
use modn_core::buckets::{BucketStore, Pack, PackModule, PACK_MODULE_MANIFEST};
use modn_core::error::{coded, ErrorCode};
use modn_core::game_modules::{ModuleRegistry, ModuleSource, ReleaseOutcome};
use modn_core::manager_roots::ManagerRoots;
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// The downloaded module files of a signed pack.
pub(super) struct FetchedModule {
    /// A folder with `module.json` and the entrypoint under its own name.
    pub(super) directory: PathBuf,
    /// The key ID of the pack signer.
    pub(super) signer: Option<String>,
}

/// A pack module that passed every check and waits for the import.
pub(super) struct Accepted {
    game: String,
    module: PackModule,
    directory: PathBuf,
    signer: String,
}

/// An imported module release to roll back if the install fails.
pub(super) struct Imported {
    game: String,
    previous: Option<String>,
}

#[derive(Deserialize)]
struct Identity {
    game_id: String,
    version: String,
}

/// Check the module of `pack` before Modn changes anything.
///
/// Returns `None` when the pack has no module, or when `main` supplies the
/// official module of the game, which keeps priority.
pub(super) fn check(
    pack: &Pack,
    reference: &str,
    fetched: Option<&FetchedModule>,
    trust_modules: bool,
    roots: &ManagerRoots,
) -> Result<Option<Accepted>> {
    let Some(module) = &pack.module else {
        return Ok(None);
    };
    let Some(fetched) = fetched else {
        return Err(coded(
            ErrorCode::InvalidArguments,
            format!(
                "the pack {reference} names a game module; Modn reads pack modules only from a signed github: release or share"
            ),
        ));
    };
    let Some(signer) = fetched.signer.clone() else {
        return Err(coded(
            ErrorCode::PackSignatureInvalid,
            format!("the pack {reference} is unsigned, so it cannot supply a game module"),
        ));
    };
    if BucketStore::new(roots)
        .official_games()?
        .contains(&pack.game)
    {
        eprintln!(
            "note: main supplies the official module of {}; Modn keeps it and ignores the pack module",
            pack.game
        );
        return Ok(None);
    }
    let manifest = std::fs::read(fetched.directory.join(PACK_MODULE_MANIFEST))?;
    let script = std::fs::read(fetched.directory.join(&module.entrypoint))?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(&manifest);
    hasher.update(&script);
    let digest = hasher.finalize().to_hex().to_string();
    if digest != module.blake3 {
        return Err(coded(
            ErrorCode::DigestMismatch,
            format!(
                "the module of {reference} has BLAKE3 {digest}, but the pack pins {}",
                module.blake3
            ),
        ));
    }
    let identity: Identity =
        serde_json::from_slice(&manifest).context("the pack module has an invalid module.json")?;
    if identity.game_id != pack.game || identity.version != module.version {
        return Err(coded(
            ErrorCode::DigestMismatch,
            format!(
                "the pack names module {} {}, but its module.json is {} {}",
                pack.game, module.version, identity.game_id, identity.version
            ),
        ));
    }
    if !trust_modules {
        return Err(coded(
            ErrorCode::ApprovalRequired,
            format!(
                "the pack {reference} carries game module {} {}, signed by {signer}; a module runs publisher code, so pass --trust-modules to accept it",
                pack.game, module.version
            ),
        ));
    }
    Ok(Some(Accepted {
        game: pack.game.clone(),
        module: module.clone(),
        directory: fetched.directory.clone(),
        signer,
    }))
}

/// Import an accepted module into the registry with its pin and rollback
/// rules. Returns the release to roll back when it became active.
pub(super) fn import(accepted: &Accepted, roots: &ManagerRoots) -> Result<Option<Imported>> {
    let registry = ModuleRegistry::new(roots);
    let previous = registry
        .active(&accepted.game)?
        .map(|active| active.module.version);
    let report = registry.import_release(
        &accepted.directory,
        ModuleSource {
            bucket: None,
            signer_key_id: Some(accepted.signer.clone()),
        },
    )?;
    let version = &accepted.module.version;
    match report.outcome {
        ReleaseOutcome::Imported => {
            eprintln!("Imported game module {} {version} from the pack", accepted.game);
            return Ok(Some(Imported {
                game: accepted.game.clone(),
                previous,
            }));
        }
        ReleaseOutcome::Pinned => eprintln!(
            "warning: game module {} is pinned; Modn keeps the pinned release and not the pack module {version}",
            accepted.game
        ),
        ReleaseOutcome::Unchanged | ReleaseOutcome::NotNewer => eprintln!(
            "note: game module {} {version} from the pack is retained; the active release stays",
            accepted.game
        ),
    }
    Ok(None)
}

/// Report the module that a real import would add.
pub(super) fn note_dry_run(accepted: &Accepted) {
    eprintln!(
        "dry run: the import would add game module {} {}, signed by {}",
        accepted.game, accepted.module.version, accepted.signer
    );
}

/// Restore the module release that was active before [`import`].
pub(super) fn roll_back(imported: &Imported, roots: &ManagerRoots) {
    let registry = ModuleRegistry::new(roots);
    let restored = match &imported.previous {
        Some(version) => registry
            .rollback(&imported.game, Some(version.as_str()))
            .map(|_| ()),
        None => registry.unregister(&imported.game),
    };
    if let Err(error) = restored {
        eprintln!(
            "warning: the install failed and Modn could not restore the previous module of {}: {error:#}",
            imported.game
        );
    }
}

/// Where [`super::remote::fetch`] stores the module files.
pub(super) fn folder(root: &Path) -> PathBuf {
    root.join("module")
}
