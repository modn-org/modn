//! Read the files of the active module release, so a pack can carry them.

use super::super::loader;
use super::{layout, ModuleRegistry, RegisteredModule};
use anyhow::{bail, Result};

/// The verified files of one retained module release.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ReleaseFiles {
    /// The release identity, digest and source.
    pub registered: RegisteredModule,
    /// The Lua entrypoint filename that the manifest names.
    pub entrypoint: String,
    /// The exact `module.json` bytes.
    pub manifest: Vec<u8>,
    /// The exact entrypoint bytes.
    pub script: Vec<u8>,
}

impl ModuleRegistry {
    /// The verified files of the active release of `game`, or `None` when
    /// the registry holds no release for it.
    ///
    /// # Errors
    ///
    /// Refuses a release whose bytes no longer match its recorded digest.
    pub fn active_files(&self, game: &str) -> Result<Option<ReleaseFiles>> {
        let Some(registered) = self.active(game)? else {
            return Ok(None);
        };
        let directory =
            layout::release_directory(&self.directory(game)?, &registered.module.version);
        let (verified, script) = loader::read_verified_module(&directory)?;
        if verified.digest != registered.blake3 {
            bail!("the active module release of {game} changed on disk; refusing to export it");
        }
        let root = directory.canonicalize()?;
        let manifest =
            loader::bounded_file(&root.join("module.json"), &root, loader::MAX_MANIFEST_BYTES)?;
        Ok(Some(ReleaseFiles {
            registered,
            entrypoint: verified.entrypoint,
            manifest,
            script: script.into_bytes(),
        }))
    }
}
