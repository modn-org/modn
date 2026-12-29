use super::checkver_update::write_atomic;
use crate::download::HttpTransport;
use anyhow::{bail, Context, Result};
use modn_core::acquisition::SourcePolicy;
use modn_core::buckets::PackageManifest;
use modn_core::checkver::append_media;
use modn_core::media::pin_media;
use serde_json::json;
use std::fs;
use std::path::Path;

pub(super) fn run(path: &Path, url: &str, dry_run: bool, json_output: bool) -> Result<()> {
    let (before, _) = read(path)?;
    if !url.starts_with("https://") {
        bail!("media URL must be HTTPS: {url}");
    }
    let (media, media_type) = pin_media(url, &HttpTransport, &SourcePolicy::default())?;
    let (text, current) = read(path)?;
    if text != before {
        bail!(
            "the package manifest changed during the download; run the command again: {}",
            path.display()
        );
    }
    if let Some(index) = current
        .media
        .iter()
        .position(|entry| entry.blake3 == media.blake3)
    {
        bail!("this image is already pinned as media entry {index}");
    }
    let updated = append_media(&text, &media)?;
    validated(&updated).context("the image cannot be added to the package manifest")?;
    if !dry_run {
        write_atomic(path, updated.as_bytes())?;
    }
    let index = current.media.len();
    if json_output {
        let value = json!({
            "manifest": path,
            "index": index,
            "media": media,
            "type": media_type.mime(),
            "written": !dry_run,
        });
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else {
        let action = if dry_run { "Would pin" } else { "Pinned" };
        let role = if index == 0 { ", the thumbnail" } else { "" };
        println!("{action} media entry {index}{role} in {}", path.display());
        println!("  url     {}", media.url);
        println!("  blake3  {}", media.blake3);
        println!("  size    {} bytes ({})", media.size, media_type.mime());
    }
    Ok(())
}

fn read(path: &Path) -> Result<(String, PackageManifest)> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("cannot read package manifest: {}", path.display()))?;
    let manifest = validated(&text)
        .with_context(|| format!("invalid package manifest: {}", path.display()))?;
    Ok((text, manifest))
}

fn validated(text: &str) -> Result<PackageManifest> {
    let manifest: PackageManifest = serde_json::from_str(text)?;
    manifest.validate(&manifest.game, &manifest.id)?;
    Ok(manifest)
}

#[cfg(test)]
#[path = "pin_image_tests.rs"]
mod tests;
