//! The content that leaves this PC with a pack: the pack, its signature, the
//! uploaded archives and the game module. `modn pack publish` sends it to a
//! GitHub release, and `modn pack share` serves it to peers.
//!
//! The publisher is responsible for the right to redistribute what they
//! upload. Modn does not vet licences; on the first upload to a destination
//! it asks the user to confirm that right.

use super::publish::{PACK_ASSET, PUBLIC_KEY_ASSET, SIGNATURE_ASSET};
use super::{installed, Installed};
use crate::catalog::{decrypt_secret, encoded_public, fingerprint};
use anyhow::{anyhow, bail, Context, Result};
use clap::Args;
use minisign::{PublicKey, SecretKey};
use modn_core::buckets::{
    BucketStore, Pack, PackFile, PackModule, PackOrigin, PackPackage, PackTrust, PackageSource,
    PACK_MODULE_MANIFEST,
};
use modn_core::game_modules::{ModuleRegistry, ReleaseFiles};
use modn_core::manager_roots::ManagerRoots;
use std::io::{BufRead, Cursor, IsTerminal, Write};
use std::path::{Path, PathBuf};

/// The options that choose what a pack carries.
#[derive(Args)]
pub(crate) struct ContentArgs {
    /// Keep a package with a download source as a reference instead of an
    /// upload. A package with only a manual source is always uploaded.
    #[arg(long)]
    reference_origins: bool,
    /// An archive to upload when the download cache does not hold it; Modn
    /// matches it to its package by BLAKE3 digest. Repeat for more archives.
    #[arg(long)]
    file: Vec<PathBuf>,
    /// Upload the active game module of the game with the pack. The official
    /// module of a `main` game is never uploaded.
    #[arg(long)]
    include_module: bool,
    /// Confirm the right to redistribute the uploaded archives.
    #[arg(long)]
    pub(super) yes: bool,
    #[arg(long)]
    path: Option<PathBuf>,
}

/// One archive that goes out beside the pack.
pub(super) struct Upload {
    pub(super) asset: String,
    pub(super) archive: PathBuf,
}

/// The bytes or the file of one named asset.
pub(super) enum AssetData {
    Bytes(Vec<u8>),
    File(PathBuf),
}

/// A pack with everything that goes out beside it.
pub(super) struct Content {
    pub(super) pack: Pack,
    pub(super) uploads: Vec<Upload>,
    module: Option<ReleaseFiles>,
    pub(super) left_out: Vec<String>,
}

/// The minisign key that signs a pack.
pub(super) struct Signer {
    secret: SecretKey,
    public: PublicKey,
}

impl Signer {
    pub(super) fn load(key: &Path, password_env: Option<&str>) -> Result<Self> {
        let key_text = std::fs::read_to_string(key)
            .with_context(|| format!("cannot read secret key: {}", key.display()))?;
        let secret = decrypt_secret(&key_text, password_env)?;
        let public = PublicKey::from_secret_key(&secret)
            .map_err(|_| anyhow!("secret key does not contain its public key"))?;
        Ok(Self { secret, public })
    }

    pub(super) fn fingerprint(&self) -> Result<String> {
        fingerprint(&self.public)
    }

    /// The minisign signature of `text`, with `destination` in the trusted
    /// comment.
    fn sign(&self, text: &str, destination: &str) -> Result<String> {
        Ok(minisign::sign(
            Some(&self.public),
            &self.secret,
            Cursor::new(text.as_bytes()),
            Some("modn pack signature"),
            Some(&format!("modn pack {destination}")),
        )
        .map_err(|error| anyhow!("cannot sign the pack: {error}"))?
        .into_string())
    }
}

/// The pack of the selected installation and the files that go with it.
pub(super) fn collect(
    args: &ContentArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
) -> Result<Content> {
    let Installed {
        game,
        entries,
        left_out,
    } = installed(args.path.clone(), roots, requested)?;
    let catalog = BucketStore::new(roots).snapshot(Some(&game))?;
    let supplied = supplied_digests(&args.file)?;
    let mut uploads = Vec::new();
    let mut files = Vec::new();
    for (entry, source) in &entries {
        let downloadable = source
            .as_ref()
            .is_some_and(|source| !matches!(source, PackageSource::Manual { .. }));
        if args.reference_origins && downloadable {
            continue;
        }
        let archive = archive_for(roots, &game, entry, &supplied)?;
        let asset = asset_name(entry, &archive);
        let release = catalog
            .releases(&entry.bucket, &game, &entry.mod_id)
            .ok()
            .and_then(|releases| {
                releases
                    .into_iter()
                    .find(|release| release.package.version == entry.version)
            });
        let url = match source {
            Some(PackageSource::Https { url, .. }) => Some(url.clone()),
            _ => None,
        };
        files.push(PackFile::new(
            entry.mod_id.clone(),
            asset.clone(),
            PackOrigin::new(
                format!("{}/{game}/{}", entry.bucket, entry.mod_id),
                url,
                release
                    .map(|release| release.package.authors)
                    .unwrap_or_default(),
            ),
        ));
        uploads.push(Upload { asset, archive });
    }
    let packages = entries.into_iter().map(|(entry, _)| entry).collect();
    let module = if args.include_module {
        Some(module_files(roots, &game)?)
    } else {
        None
    };
    let mut pack = Pack::new(game, packages)?.with_files(files)?;
    if let Some(files) = &module {
        pack = pack.with_module(PackModule::new(
            files.registered.module.version.clone(),
            files.registered.blake3.clone(),
            files.entrypoint.clone(),
        ))?;
    }
    Ok(Content {
        pack,
        uploads,
        module,
        left_out,
    })
}

impl Content {
    /// The number of uploaded archives and modules.
    fn upload_count(&self) -> usize {
        self.uploads.len() + usize::from(self.module.is_some())
    }

    /// Every asset in upload order: the pack, its signature and public key
    /// when `signer` is set, the module files, then the archives.
    pub(super) fn assets(
        &self,
        signer: Option<&Signer>,
        destination: &str,
    ) -> Result<Vec<(String, AssetData)>> {
        let text = self.pack.to_json()?;
        let mut assets = Vec::new();
        if let Some(signer) = signer {
            assets.push((
                SIGNATURE_ASSET.to_owned(),
                AssetData::Bytes(signer.sign(&text, destination)?.into_bytes()),
            ));
            assets.push((
                PUBLIC_KEY_ASSET.to_owned(),
                AssetData::Bytes(encoded_public(&signer.public)?.into_bytes()),
            ));
        }
        assets.insert(
            0,
            (PACK_ASSET.to_owned(), AssetData::Bytes(text.into_bytes())),
        );
        if let (Some(files), Some(entry)) = (&self.module, &self.pack.module) {
            assets.push((
                PACK_MODULE_MANIFEST.to_owned(),
                AssetData::Bytes(files.manifest.clone()),
            ));
            assets.push((entry.script_asset(), AssetData::Bytes(files.script.clone())));
        }
        for upload in &self.uploads {
            assets.push((
                upload.asset.clone(),
                AssetData::File(upload.archive.clone()),
            ));
        }
        Ok(assets)
    }

    /// Ask once per destination for the right to redistribute the uploads.
    /// `refusal` names the action for the message without a terminal.
    pub(super) fn confirm_redistribution(
        &self,
        destination: &str,
        refusal: &str,
        yes: bool,
        roots: &ManagerRoots,
    ) -> Result<()> {
        let count = self.upload_count();
        let trust = PackTrust::new(roots);
        if count == 0 || trust.redistribution_confirmed(destination)? {
            return Ok(());
        }
        if !yes {
            ask(count, destination, refusal)?;
        }
        trust.confirm_redistribution(destination)
    }
}

fn ask(count: usize, destination: &str, refusal: &str) -> Result<()> {
    if !std::io::stdin().is_terminal() {
        bail!(
            "{refusal} {count} archives to {destination}; pass --yes to confirm that you have \
             the right to redistribute them"
        );
    }
    let mut output = std::io::stderr();
    write!(
        output,
        "This sends {count} archives to {destination}. Do you have the right to redistribute \
         them? [y/N] "
    )?;
    output.flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    if !matches!(answer.trim(), "y" | "Y" | "yes" | "Yes") {
        bail!("cancelled: the right to redistribute was not confirmed");
    }
    Ok(())
}

/// The files of the active module of `game`, which must not be official.
fn module_files(roots: &ManagerRoots, game: &str) -> Result<ReleaseFiles> {
    if BucketStore::new(roots)
        .official_games()?
        .iter()
        .any(|official| official == game)
    {
        bail!("main supplies the official module of {game}; a pack does not carry it");
    }
    ModuleRegistry::new(roots)
        .active_files(game)?
        .with_context(|| format!("the module registry holds no release of {game} to include"))
}

fn file_digest(path: &Path) -> Result<String> {
    let mut hasher = blake3::Hasher::new();
    let mut file = std::fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    std::io::copy(&mut file, &mut hasher).with_context(|| format!("read {}", path.display()))?;
    Ok(hasher.finalize().to_hex().to_string())
}

fn supplied_digests(files: &[PathBuf]) -> Result<Vec<(String, PathBuf)>> {
    files
        .iter()
        .map(|file| Ok((file_digest(file)?, file.clone())))
        .collect()
}

/// The archive of `entry`: a supplied file or a verified cache entry with
/// its pin.
fn archive_for(
    roots: &ManagerRoots,
    game: &str,
    entry: &PackPackage,
    supplied: &[(String, PathBuf)],
) -> Result<PathBuf> {
    if let Some((_, file)) = supplied.iter().find(|(digest, _)| *digest == entry.blake3) {
        return Ok(file.clone());
    }
    for cached in roots.archive_cache().entries(Some(&entry.mod_id))? {
        if cached.game_id == game
            && cached.version == entry.version
            && !cached.retired
            && file_digest(&cached.path)? == entry.blake3
        {
            return Ok(cached.path);
        }
    }
    bail!(
        "the archive of {} {} is not in the download cache; supply it with --file, or pass \
         --reference-origins when the package has a download source",
        entry.mod_id,
        entry.version
    )
}

fn asset_name(entry: &PackPackage, archive: &Path) -> String {
    let safe = |text: &str| -> String {
        text.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    };
    let extension = archive
        .extension()
        .and_then(|extension| extension.to_str())
        .map_or_else(
            || "zip".to_owned(),
            |extension| safe(&extension.to_ascii_lowercase()),
        );
    format!("{}-{}.{extension}", entry.mod_id, safe(&entry.version))
}
