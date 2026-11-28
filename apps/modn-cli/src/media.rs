//! `modn media`: download the pinned media of a cataloged mod into the cache.

use crate::catalog_install;
use crate::download::HttpTransport;
use anyhow::Result;
use modn_core::acquisition::SourcePolicy;
use modn_core::buckets::BucketStore;
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::media::MediaCache;
use serde_json::json;

pub(super) fn run(
    target: &str,
    index: Option<usize>,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
) -> Result<()> {
    let catalog = BucketStore::new(roots).snapshot(game)?;
    let package = catalog_install::resolve(target, &catalog, json)?;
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
    let cache = MediaCache::new(roots.archive_cache_root());
    let policy = SourcePolicy::default();
    let mut fetched = Vec::new();
    for index in selected {
        let entry = &media[index];
        let cached = cache.fetch(entry, &HttpTransport, &policy)?;
        fetched.push(json!({
            "index": index,
            "url": entry.url,
            "blake3": entry.blake3,
            "size": entry.size,
            "type": cached.media_type.mime(),
            "path": cached.path,
        }));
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
