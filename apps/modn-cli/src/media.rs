use crate::catalog_install;
use crate::download::HttpTransport;
use crate::progress::Progress;
use anyhow::Result;
use clap::Args;
use modn_core::acquisition::SourcePolicy;
use modn_core::buckets::{BucketSnapshot, BucketStore, Media};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::media::{CachedMedia, MediaCache, MEDIA_CACHE_LIMIT};
use serde_json::{json, Value};

mod thumbnails;

#[derive(Args)]
pub(super) struct MediaArgs {
    /// Catalog mod ID, `game/mod` or `bucket/game/mod`; several need `--thumbnails`.
    #[arg(required = true, value_name = "TARGET")]
    targets: Vec<String>,

    /// Fetch only the media entry at this zero-based index.
    #[arg(long, conflicts_with = "thumbnails")]
    index: Option<usize>,

    /// Fetch only the first image of each mod and report a failure per mod.
    #[arg(long)]
    thumbnails: bool,
}

pub(super) fn run(
    args: &MediaArgs,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    let catalog = BucketStore::new(roots).snapshot(game)?;
    let cache = MediaCache::new(roots.archive_cache_root());
    if args.thumbnails {
        thumbnails::run(&args.targets, &catalog, &cache, json, progress.control())?;
    } else if let [target] = args.targets.as_slice() {
        fetch_one(target, args.index, &catalog, &cache, json)?;
    } else {
        return Err(coded(
            ErrorCode::InvalidArguments,
            "several mods need --thumbnails",
        ));
    }
    cache.prune(MEDIA_CACHE_LIMIT)
}

fn fetch_one(
    target: &str,
    index: Option<usize>,
    catalog: &BucketSnapshot,
    cache: &MediaCache,
    json: bool,
) -> Result<()> {
    let package = catalog_install::resolve(target, catalog, json)?;
    let media = &package.package.media;
    let selected: Vec<usize> = match index {
        Some(index) if index < media.len() => vec![index],
        Some(index) => {
            return Err(coded(
                ErrorCode::InvalidArguments,
                format!(
                    "{} declares {} media files; index {index} does not exist",
                    package.package.id,
                    media.len()
                ),
            ))
        }
        None => (0..media.len()).collect(),
    };
    let policy = SourcePolicy::default();
    let mut fetched = Vec::new();
    for index in selected {
        let entry = &media[index];
        let cached = cache.fetch(entry, &HttpTransport, &policy)?;
        fetched.push(entry_json(index, entry, &cached));
    }
    if json {
        let value = json!({
            "bucket": package.bucket,
            "game": package.package.game,
            "mod": package.package.id,
            "version": package.package.version,
            "media": fetched,
        });
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else if fetched.is_empty() {
        println!("{} declares no media.", package.package.id);
    } else {
        for item in &fetched {
            println!(
                "{} {} {}",
                item["index"],
                item["type"].as_str().unwrap_or_default(),
                item["path"].as_str().unwrap_or_default()
            );
        }
    }
    Ok(())
}

fn entry_json(index: usize, entry: &Media, cached: &CachedMedia) -> Value {
    json!({
        "index": index,
        "url": entry.url,
        "blake3": entry.blake3,
        "size": entry.size,
        "type": cached.media_type.mime(),
        "path": cached.path,
    })
}
