//! The ZIP sources that one sync tries, in order.
//!
//! A registered sync tries the registration's source and then the stored
//! mirrors. A followed sync tries the hosts of the signed record instead.
//! Every mirror is validated before the sync can fetch it.

use super::{BucketStore, ZipCatalogSource};
use crate::buckets::mirrors::CatalogHost;
use anyhow::{bail, Context, Result};

/// The ordered ZIP sources of one sync, the primary first.
pub(super) struct ZipCandidates {
    pub(super) primary: CatalogHost,
    pub(super) sources: Vec<ZipCatalogSource>,
    /// Stored mirrors that failed validation, one line each.
    pub(super) failures: Vec<String>,
}

impl BucketStore {
    /// The ZIP sources to try for `name`, primary first.
    ///
    /// `hosts` replaces the registered hosts with the hosts of a signed
    /// followed-key record. Those hosts are all validated here, so an invalid
    /// one refuses the sync before any registration changes. A stored mirror
    /// that no longer validates is skipped and reported as a failure.
    pub(super) fn zip_candidates(
        &self,
        name: &str,
        source: ZipCatalogSource,
        registered: bool,
        hosts: Option<&[CatalogHost]>,
    ) -> Result<ZipCandidates> {
        if let Some(hosts) = hosts {
            return followed_candidates(name, hosts);
        }
        source.validate()?;
        let primary = CatalogHost::from(&source);
        let mut sources = vec![source];
        let mut failures = Vec::new();
        if registered {
            for mirror in self.stored_mirrors(name)? {
                let Some(candidate) = mirror.zip_source() else {
                    continue;
                };
                if let Err(error) = candidate.validate() {
                    failures.push(format!("{}: {error:#}", mirror.label()));
                    continue;
                }
                if !sources.contains(&candidate) {
                    sources.push(candidate);
                }
            }
        }
        Ok(ZipCandidates {
            primary,
            sources,
            failures,
        })
    }
}

fn followed_candidates(name: &str, hosts: &[CatalogHost]) -> Result<ZipCandidates> {
    let mut sources = Vec::new();
    for host in hosts {
        let Some(candidate) = host.zip_source() else {
            continue;
        };
        candidate
            .validate()
            .with_context(|| format!("invalid ZIP host {}", host.label()))?;
        if !sources.contains(&candidate) {
            sources.push(candidate);
        }
    }
    let Some(primary) = sources.first().cloned() else {
        bail!("the signed record of catalog {name} names no ZIP host");
    };
    Ok(ZipCandidates {
        primary: CatalogHost::from(&primary),
        sources,
        failures: Vec::new(),
    })
}
