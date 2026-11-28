//! `modn pack publish`: sign a pack of the selected installation and
//! publish it, with the chosen archives, as a GitHub release.
//!
//! The publisher is responsible for the right to redistribute what they
//! upload. Modn does not vet licences; on the first publish to a repository
//! it asks the user to confirm that right.

use super::github;
use super::{installed, Installed};
use crate::catalog::{decrypt_secret, encoded_public, fingerprint};
use anyhow::{anyhow, bail, Context, Result};
use clap::Args;
use minisign::PublicKey;
use modn_core::buckets::{
    BucketStore, Pack, PackFile, PackModule, PackOrigin, PackPackage, PackTrust, PackageSource,
    PACK_MODULE_MANIFEST,
};
use modn_core::game_modules::{ModuleRegistry, ReleaseFiles};
use modn_core::manager_roots::ManagerRoots;
use serde_json::json;
use std::io::{BufRead, Cursor, IsTerminal, Write};
use std::path::{Path, PathBuf};

/// The release asset names of a published pack.
pub(super) const PACK_ASSET: &str = "pack.json";
pub(super) const SIGNATURE_ASSET: &str = "pack.json.minisig";
pub(super) const PUBLIC_KEY_ASSET: &str = "pack.pub";

#[derive(Args)]
pub(crate) struct PublishArgs {
    /// The GitHub repository of the release: owner/repo.
    #[arg(long, value_name = "OWNER/REPO")]
    github: String,
    /// The tag of the new release.
    #[arg(long)]
    tag: String,
    /// The minisign secret key that signs the pack, from `modn catalog keygen`.
    #[arg(long)]
    key: PathBuf,
    /// The environment variable that holds the password of an encrypted key.
    #[arg(long)]
    password_env: Option<String>,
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
    yes: bool,
    #[arg(long)]
    path: Option<PathBuf>,
}

struct Upload {
    asset: String,
    archive: PathBuf,
}

pub(super) fn run(
    args: &PublishArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
) -> Result<()> {
    github::check_repository(&args.github)?;
    github::check_tag(&args.tag)?;
    let token = github::token()?;
    let key_text = std::fs::read_to_string(&args.key)
        .with_context(|| format!("cannot read secret key: {}", args.key.display()))?;
    let secret = decrypt_secret(&key_text, args.password_env.as_deref())?;
    let public = PublicKey::from_secret_key(&secret)
        .map_err(|_| anyhow!("secret key does not contain its public key"))?;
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
    let count = uploads.len() + usize::from(module.is_some());
    let trust = PackTrust::new(roots);
    if count > 0 && !trust.redistribution_confirmed(&args.github)? {
        confirm_redistribution(args, count)?;
        trust.confirm_redistribution(&args.github)?;
    }

    let text = pack.to_json()?;
    let signature = minisign::sign(
        Some(&public),
        &secret,
        Cursor::new(text.as_bytes()),
        Some("modn pack signature"),
        Some(&format!("modn pack {}@{}", args.github, args.tag)),
    )
    .map_err(|error| anyhow!("cannot sign the pack: {error}"))?
    .into_string();
    let upload_url = github::create_release(
        &args.github,
        &args.tag,
        &format!(
            "Modn pack for {} with {} packages.",
            pack.game,
            pack.packages.len()
        ),
        &token,
    )?;
    github::upload(&upload_url, PACK_ASSET, text.as_bytes(), &token)?;
    github::upload(&upload_url, SIGNATURE_ASSET, signature.as_bytes(), &token)?;
    github::upload(
        &upload_url,
        PUBLIC_KEY_ASSET,
        encoded_public(&public)?.as_bytes(),
        &token,
    )?;
    if let (Some(files), Some(entry)) = (&module, &pack.module) {
        github::upload(&upload_url, PACK_MODULE_MANIFEST, &files.manifest, &token)?;
        github::upload(&upload_url, &entry.script_asset(), &files.script, &token)?;
    }
    for upload in &uploads {
        let bytes = std::fs::read(&upload.archive)
            .with_context(|| format!("read {}", upload.archive.display()))?;
        github::upload(&upload_url, &upload.asset, &bytes, &token)?;
    }
    let reference = format!("github:{}@{}", args.github, args.tag);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "reference": reference,
                "signer": fingerprint(&public)?,
                "packages": pack.packages.len(),
                "uploaded": uploads.iter().map(|upload| &upload.asset).collect::<Vec<_>>(),
                "module": pack.module,
                "left_out": left_out,
            }))?
        );
    } else {
        println!(
            "Published {} packages and {} archives as {reference}",
            pack.packages.len(),
            uploads.len()
        );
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

fn confirm_redistribution(args: &PublishArgs, uploads: usize) -> Result<()> {
    if args.yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        bail!(
            "publishing uploads {uploads} archives to {}; pass --yes to confirm that you have \
             the right to redistribute them",
            args.github
        );
    }
    let mut output = std::io::stderr();
    write!(
        output,
        "This uploads {uploads} archives to {}. Do you have the right to redistribute them? [y/N] ",
        args.github
    )?;
    output.flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    if !matches!(answer.trim(), "y" | "Y" | "yes" | "Yes") {
        bail!("publish cancelled: the right to redistribute was not confirmed");
    }
    Ok(())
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
