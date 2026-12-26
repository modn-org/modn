use super::{unreachable_catalog, CatalogTransport, FetchedCatalog};
use crate::buckets::mirrors::CatalogHost;
use crate::buckets::revision::CatalogKind;
use crate::buckets::store::BucketStore;
use crate::buckets::test_hooks::known_source_redirect;
use crate::error::{code_of, ErrorCode};
use anyhow::{bail, Context, Result};
use std::fs;
use tempfile::TempDir;

pub(super) struct Candidates {
    pub(super) primary: CatalogHost,
    pub(super) sources: Vec<CatalogHost>,
    pub(super) failures: Vec<String>,
}

pub(super) fn redirect_known(host: &CatalogHost) -> Option<CatalogHost> {
    match host {
        CatalogHost::Git { remote, revision } => {
            known_source_redirect(remote).map(|remote| CatalogHost::git(remote, revision.clone()))
        }
        CatalogHost::Zip { url } => known_source_redirect(url).map(CatalogHost::zip),
    }
}

pub(super) fn fetch_first(
    transport: &mut dyn CatalogTransport,
    name: &str,
    sources: &[CatalogHost],
    stage: &TempDir,
    failed_sources: &mut Vec<String>,
) -> Result<(FetchedCatalog, CatalogHost)> {
    for (index, candidate) in sources.iter().enumerate() {
        let attempt = stage.path().join(format!("source-{index}"));
        fs::create_dir_all(&attempt)?;
        match transport.fetch(&attempt, candidate) {
            Ok(fetched) => return Ok((fetched, candidate.clone())),
            Err(error) => {
                let code = code_of(&error);
                if code == Some(ErrorCode::Cancelled) {
                    return Err(error);
                }
                if code == Some(ErrorCode::GitProcessTreeNotStopped) {
                    return Err(error);
                }
                let _ = fs::remove_dir_all(&attempt);
                failed_sources.push(format!("{}: {error:#}", candidate.label()));
            }
        }
    }
    Err(unreachable_catalog(name, failed_sources))
}

pub(super) fn record_candidates(
    kind: CatalogKind,
    name: &str,
    hosts: &[CatalogHost],
) -> Result<Candidates> {
    let mut sources = Vec::new();
    for host in hosts.iter().filter(|host| host.kind() == kind) {
        host.validate_source()
            .with_context(|| format!("invalid {kind} host {}", host.label()))?;
        if !sources.contains(host) {
            sources.push(host.clone());
        }
    }
    let Some(primary) = sources.first().cloned() else {
        bail!("the signed record of catalog {name} names no {kind} host");
    };
    Ok(Candidates {
        primary,
        sources,
        failures: Vec::new(),
    })
}

pub(super) fn registered_candidates(
    store: &BucketStore,
    kind: CatalogKind,
    name: &str,
    primary: CatalogHost,
    registered: bool,
) -> Result<Candidates> {
    primary.validate_source()?;
    let mut sources = vec![primary.clone()];
    let mut failures = Vec::new();
    if registered {
        for mirror in store.stored_mirrors(name)? {
            if mirror.kind() != kind {
                continue;
            }
            if let Err(error) = mirror.validate_source() {
                failures.push(format!("{}: {error:#}", mirror.label()));
                continue;
            }
            if !sources.contains(&mirror) {
                sources.push(mirror);
            }
        }
    }
    Ok(Candidates {
        primary,
        sources,
        failures,
    })
}
