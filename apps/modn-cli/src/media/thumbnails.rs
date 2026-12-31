use super::entry_json;
use crate::batch::{Batch, BATCH_TIME};
use crate::catalog_install::{self, AmbiguousTarget};
use crate::download::HttpTransport;
use anyhow::Result;
use modn_core::acquisition::{SourcePolicy, SourceTransport};
use modn_core::buckets::{BucketPackage, BucketSnapshot, Media};
use modn_core::error::{code_of, coded, ErrorCode};
use modn_core::media::{CachedMedia, MediaCache};
use modn_core::progress::{interrupt_token, CancellationToken, OperationControl};
use serde_json::{json, Value};
use std::time::Duration;

pub(super) fn run(
    targets: &[String],
    catalog: &BucketSnapshot,
    cache: &MediaCache,
    json: bool,
    control: &OperationControl,
) -> Result<()> {
    let packages: Vec<Result<BucketPackage>> = targets
        .iter()
        .map(|target| catalog_install::resolve(target, catalog, true))
        .collect();
    let wanted = packages
        .iter()
        .map(|package| package.as_ref().ok()?.package.media.first().cloned())
        .collect();
    let images = fetch_all(
        wanted,
        cache,
        HttpTransport,
        BATCH_TIME,
        control,
        Some(interrupt_token()),
    )?;
    let mods: Vec<Value> = targets
        .iter()
        .zip(&packages)
        .zip(&images)
        .map(|((target, package), image)| mod_json(target, package, image.as_ref()))
        .collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&json!({"mods": mods}))?);
        return Ok(());
    }
    for item in &mods {
        let target = item["target"].as_str().unwrap_or_default();
        if let Some(message) = item["error"]["message"].as_str() {
            println!("{target} failed: {message}");
        } else if let Some(path) = item["media"][0]["path"].as_str() {
            println!("{target} {path}");
        } else {
            println!("{target} declares no media.");
        }
    }
    Ok(())
}

pub(super) fn fetch(
    media: &Media,
    cache: &MediaCache,
    control: &OperationControl,
) -> Result<CachedMedia> {
    fetch_all(
        vec![Some(media.clone())],
        cache,
        HttpTransport,
        BATCH_TIME,
        control,
        Some(interrupt_token()),
    )?
    .pop()
    .flatten()
    .expect("one wanted image gives one answer")
}

fn mod_json(
    target: &str,
    package: &Result<BucketPackage>,
    image: Option<&Result<CachedMedia>>,
) -> Value {
    let package = match package {
        Ok(package) => package,
        Err(error) => return json!({"target": target, "media": [], "error": error_json(error)}),
    };
    let (media, error) = match (package.package.media.first(), image) {
        (Some(entry), Some(Ok(cached))) => (vec![entry_json(0, entry, cached)], Value::Null),
        (_, Some(Err(error))) => (Vec::new(), error_json(error)),
        _ => (Vec::new(), Value::Null),
    };
    json!({
        "target": target,
        "bucket": package.bucket,
        "game": package.package.game,
        "mod": package.package.id,
        "version": package.package.version,
        "media": media,
        "error": error,
    })
}

fn error_json(error: &anyhow::Error) -> Value {
    let code = if error.downcast_ref::<AmbiguousTarget>().is_some() {
        ErrorCode::AmbiguousTarget
    } else {
        code_of(error).unwrap_or(ErrorCode::DownloadFailed)
    };
    json!({"code": code.as_str(), "message": format!("{error:#}")})
}

fn fetch_all<T>(
    wanted: Vec<Option<Media>>,
    cache: &MediaCache,
    transport: T,
    limit: Duration,
    control: &OperationControl,
    interrupt: Option<&CancellationToken>,
) -> Result<Vec<Option<Result<CachedMedia>>>>
where
    T: SourceTransport + Send + Sync + 'static,
{
    let cache = cache.clone();
    Batch {
        limit,
        control,
        interrupt,
    }
    .run(
        wanted,
        move |media| cache.fetch(media, &transport, &SourcePolicy::default()),
        |media| unfinished(media, limit),
    )
}

fn unfinished(media: &Media, limit: Duration) -> anyhow::Error {
    coded(
        ErrorCode::DownloadFailed,
        format!(
            "media download did not finish in {} seconds: {}",
            limit.as_secs(),
            media.url
        ),
    )
}

#[cfg(test)]
#[path = "thumbnails_tests.rs"]
mod tests;
