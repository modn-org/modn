mod acquire;
mod fallback;
mod http;
#[path = "nexus_download.rs"]
pub(super) mod nexus_download;

#[cfg(test)]
pub(super) use acquire::download;
pub(super) use acquire::resolver;

use crate::commands::CacheCommand;
use crate::nxm::NxmLink;
use crate::progress::Progress;
use anyhow::{bail, Result};
pub(crate) use http::{fetch_measured, HttpTransport};
use modn_core::acquisition::SourceTransport;
use modn_core::acquisition::{
    source_cache_url, ArchiveCache, CacheEntry, FetchError, RecordedArchive, SourceAttempt,
    SourcePolicy,
};
use modn_core::buckets::{BucketPackage, PackageSource};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
#[cfg(test)]
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;

#[cfg(test)]
use anyhow::Context;

#[cfg(test)]
thread_local! {
    pub(super) static TEST_RESPONSES: std::cell::RefCell<Option<BTreeMap<String, Vec<u8>>>> = const { std::cell::RefCell::new(None) };
    pub(super) static TEST_CALLS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    pub(super) static TEST_METADATA_FAILURES: std::cell::RefCell<Option<BTreeMap<String, Vec<FetchError>>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn take_metadata_failure(url: &str) -> Option<FetchError> {
    TEST_METADATA_FAILURES.with(|failures| {
        let mut failures = failures.borrow_mut();
        let queue = failures.as_mut()?.get_mut(url)?;
        if queue.is_empty() {
            return None;
        }
        TEST_CALLS.with(|calls| calls.borrow_mut().push(url.to_owned()));
        Some(queue.remove(0))
    })
}

#[cfg(test)]
fn fixture_response(url: &str) -> Option<Result<Box<dyn Read>>> {
    TEST_RESPONSES.with(|responses| {
        responses.borrow().as_ref().map(|responses| {
            TEST_CALLS.with(|calls| calls.borrow_mut().push(url.to_owned()));
            responses
                .get(url)
                .cloned()
                .map(|bytes| Box::new(std::io::Cursor::new(bytes)) as Box<dyn Read>)
                .with_context(|| format!("unexpected fixture request: {url}"))
        })
    })
}

fn retryable(error: &FetchError) -> bool {
    match error {
        FetchError::Timeout | FetchError::Network(_) => true,
        FetchError::Http(status) => (500..600).contains(status),
        _ => false,
    }
}

fn transport_io(error: &std::io::Error) -> Option<FetchError> {
    if let Some(transient) = match error.kind() {
        std::io::ErrorKind::TimedOut => Some(FetchError::Timeout),
        std::io::ErrorKind::ConnectionReset
        | std::io::ErrorKind::ConnectionAborted
        | std::io::ErrorKind::BrokenPipe
        | std::io::ErrorKind::UnexpectedEof => Some(FetchError::Network(error.to_string())),
        _ => None,
    } {
        return Some(transient);
    }
    // ureq wraps a body-read timeout as `io::Error` of kind `Other` and keeps
    // the original error as the source. Classify only the transport variants;
    // a decode, policy or non-ureq error stays final.
    let ureq = error.get_ref()?.downcast_ref::<ureq::Error>()?;
    match ureq {
        ureq::Error::Timeout(_) => Some(FetchError::Timeout),
        ureq::Error::ConnectionFailed | ureq::Error::HostNotFound => {
            Some(FetchError::Network(ureq.to_string()))
        }
        ureq::Error::Io(inner) => match inner.kind() {
            std::io::ErrorKind::TimedOut => Some(FetchError::Timeout),
            std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::BrokenPipe
            | std::io::ErrorKind::UnexpectedEof => Some(FetchError::Network(inner.to_string())),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn transport() -> &'static dyn SourceTransport {
    &HttpTransport
}

pub(super) fn fetch_catalog(url: &str) -> anyhow::Result<Box<dyn Read>> {
    let policy = SourcePolicy::default();
    let mut attempt = 0;
    loop {
        match HttpTransport.open(url, &policy) {
            Ok(body) => return Ok(body.reader),
            Err(error) if attempt < policy.retries() && retryable(&error) => attempt += 1,
            Err(error) => bail!("catalog download failed: {error}"),
        }
    }
}
pub(super) fn validate_links(links: &[NxmLink], releases: &[&BucketPackage]) -> Result<()> {
    let packages: Vec<(&str, u64, u64)> = releases
        .iter()
        .flat_map(|release| release.package.sources.iter())
        .filter_map(|source| match source {
            PackageSource::Nexus {
                game_domain,
                mod_id,
                file_id,
                ..
            } => Some((game_domain.as_str(), *mod_id, *file_id)),
            _ => None,
        })
        .collect();
    nexus_download::validate_links(links, &packages)
}

fn nexus_label(game_domain: &str, mod_id: u64, file_id: u64, file_name: &str) -> String {
    format!("Nexus Mods: {game_domain} mod {mod_id} file {file_id} ({file_name})")
}

pub(super) fn source_label(source: &PackageSource) -> Option<String> {
    match source {
        PackageSource::Nexus {
            game_domain,
            mod_id,
            file_id,
            file_name,
        } => Some(nexus_label(game_domain, *mod_id, *file_id, file_name)),
        _ => source_cache_url(source).ok().flatten(),
    }
}

pub(super) fn acquire_recorded(
    cache: &ArchiveCache,
    game_id: &str,
    mod_id: &str,
    version: &str,
    source: &PackageSource,
    blake3: &str,
    progress: &Progress,
) -> Result<PathBuf> {
    let recorded = RecordedArchive {
        game_id,
        mod_id,
        version,
        source,
        blake3,
    };
    cache.acquire_recorded(
        &recorded,
        &HttpTransport,
        SourcePolicy::default(),
        |action| Ok(Some(fallback::resolve_candidate(action.clone()))),
        progress.control(),
    )
}

pub(super) fn downloads_json(attempts: &[SourceAttempt]) -> Vec<serde_json::Value> {
    attempts
        .iter()
        .map(|attempt| {
            serde_json::json!({
                "source": attempt.source,
                "attempt": attempt.attempt,
                "outcome": if attempt.succeeded() { "ok" } else { "failed" },
                "reason": attempt.failure.as_ref().map(ToString::to_string),
            })
        })
        .collect()
}

#[cfg(test)]
pub(super) struct SuppliedArchive {
    pub(super) path: PathBuf,
    pub(super) blake3: String,
}

#[cfg(test)]
pub(super) fn serving_source(
    reference: &str,
    supplied: &BTreeMap<String, SuppliedArchive>,
    served: &BTreeMap<String, PackageSource>,
    release: &BucketPackage,
) -> PackageSource {
    if let Some(file) = supplied.get(reference) {
        if release.package.pin() == Some(file.blake3.as_str()) {
            if let Some(source) = refetchable_source(&release.package.sources) {
                return source.clone();
            }
        }
        let filename = file
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        return PackageSource::Manual { filename };
    }
    served
        .get(reference)
        .cloned()
        .unwrap_or_else(|| release.package.primary_source().clone())
}

#[cfg(test)]
fn refetchable_source(sources: &[PackageSource]) -> Option<&PackageSource> {
    sources.iter().find(|source| {
        matches!(
            source,
            PackageSource::Https { .. } | PackageSource::GithubRelease { .. }
        )
    })
}

fn active_digests(roots: &ManagerRoots) -> Result<std::collections::BTreeSet<String>> {
    let db = roots.state_database();
    if !db.exists() {
        return Ok(std::collections::BTreeSet::new());
    }
    modn_core::state::Store::open_readonly(&db)?.active_archive_digests()
}

fn refuse_needed_copies(entries: &[CacheEntry], roots: &ManagerRoots) -> Result<()> {
    let used = active_digests(roots)?;
    let names: Vec<String> = entries
        .iter()
        .filter(|entry| entry.is_needed_copy(&used))
        .map(|entry| format!("  {} {}", entry.mod_id, entry.version))
        .collect();
    if names.is_empty() {
        return Ok(());
    }
    Err(coded(
        ErrorCode::ApprovalRequired,
        format!(
            "an installed mod or an undo still needs these copies of archives from a file, and \
             Modn may not be able to download them again:\n{}\nPass --yes to remove them too.",
            names.join("\n")
        ),
    ))
}

pub(super) fn run(command: CacheCommand, roots: &ManagerRoots, json: bool) -> Result<()> {
    let cache = roots.archive_cache();
    let (entries, removed, unused_summary) = match command {
        CacheCommand::Show { mod_id } => {
            let entries = cache.entries(mod_id.as_deref())?;
            let summary = if mod_id.is_none() {
                let used = active_digests(roots)?;
                let unused = cache.unused_entries(&used)?;
                let unused_bytes: u64 = unused.iter().map(|entry| entry.bytes).sum();
                Some((unused.len(), unused_bytes))
            } else {
                None
            };
            (entries, false, summary)
        }
        CacheCommand::Rm {
            mod_id,
            all,
            unused,
            yes,
        } => match (mod_id, all, unused) {
            (Some(_), true, _) | (Some(_), _, true) | (_, true, true) => {
                bail!("choose a mod ID, --unused, or --all, not more than one")
            }
            (None, false, false) => bail!("name a mod ID to remove, or pass --unused or --all"),
            (None, false, true) => (cache.remove_unused(|| active_digests(roots))?, true, None),
            (mod_id, _, false) => {
                let entries = cache.entries(mod_id.as_deref())?;
                if !yes {
                    refuse_needed_copies(&entries, roots)?;
                }
                cache.remove_entries(&entries)?;
                (entries, true, None)
            }
        },
    };
    let bytes: u64 = entries.iter().map(|entry| entry.bytes).sum();
    let local: Vec<u64> = entries
        .iter()
        .filter(|entry| entry.local)
        .map(|entry| entry.bytes)
        .collect();
    let local_bytes: u64 = local.iter().sum();
    if json {
        let mut payload = serde_json::json!({
            "cache": cache.root(),
            "removed": removed,
            "entries": entries,
            "bytes": bytes,
            "local_count": local.len(),
            "local_bytes": local_bytes,
        });
        if let (Some((unused_count, unused_bytes)), Some(object)) =
            (unused_summary, payload.as_object_mut())
        {
            object.insert("unused_count".to_owned(), serde_json::json!(unused_count));
            object.insert("unused_bytes".to_owned(), serde_json::json!(unused_bytes));
        }
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }
    for entry in &entries {
        let retired = if entry.retired { ", retired" } else { "" };
        let local = if entry.local { ", from a file" } else { "" };
        println!(
            "{} {} {} ({} bytes{retired}{local})",
            entry.game_id, entry.mod_id, entry.version, entry.bytes
        );
    }
    let verb = if removed { "Removed" } else { "Total" };
    println!("{verb}: {} file(s), {bytes} bytes", entries.len());
    if !local.is_empty() {
        println!(
            "Copies of archives from a file: {} file(s), {local_bytes} bytes",
            local.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod serving_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod validation_tests;
