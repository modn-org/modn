//! `modn pack publish`: sign a pack of the selected installation and
//! publish it, with the chosen archives, as a GitHub release.

use super::content::{self, AssetData, ContentArgs, Signer};
use super::github;
use anyhow::{Context, Result};
use clap::Args;
use modn_core::manager_roots::ManagerRoots;
use serde_json::json;
use std::path::PathBuf;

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
    #[command(flatten)]
    content: ContentArgs,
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
    let signer = Signer::load(&args.key, args.password_env.as_deref())?;
    let content = content::collect(&args.content, roots, requested)?;
    content.confirm_redistribution(&args.github, "publishing uploads", args.content.yes, roots)?;
    let assets = content.assets(Some(&signer), &format!("{}@{}", args.github, args.tag))?;
    let pack = &content.pack;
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
    for (name, data) in &assets {
        match data {
            AssetData::Bytes(bytes) => github::upload(&upload_url, name, bytes, &token)?,
            AssetData::File(archive) => {
                let bytes = std::fs::read(archive)
                    .with_context(|| format!("read {}", archive.display()))?;
                github::upload(&upload_url, name, &bytes, &token)?;
            }
        }
    }
    let reference = format!("github:{}@{}", args.github, args.tag);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "reference": reference,
                "signer": signer.fingerprint()?,
                "packages": pack.packages.len(),
                "uploaded": content.uploads.iter().map(|upload| &upload.asset).collect::<Vec<_>>(),
                "module": pack.module,
                "left_out": content.left_out,
            }))?
        );
    } else {
        println!(
            "Published {} packages and {} archives as {reference}",
            pack.packages.len(),
            content.uploads.len()
        );
    }
    Ok(())
}
