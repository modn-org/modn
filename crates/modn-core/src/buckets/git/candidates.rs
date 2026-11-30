//! The Git sources that one sync tries, in order.
//!
//! A registered sync tries the registration's source and then the stored
//! mirrors. A followed sync tries the hosts of the signed record instead.
//! Every mirror is validated before the sync can fetch it.

use super::{BucketStore, GitCatalogSource};
use crate::buckets::mirrors::CatalogHost;
use anyhow::{bail, Context, Result};

/// The ordered Git sources of one sync, the primary first.
pub(super) struct GitCandidates {
    pub(super) primary: CatalogHost,
    pub(super) sources: Vec<GitCatalogSource>,
    /// Stored mirrors that failed validation, one line each.
    pub(super) failures: Vec<String>,
}

impl BucketStore {
    /// The Git sources to try for `name`, primary first.
    ///
    /// `hosts` replaces the registered hosts with the hosts of a signed
    /// followed-key record. Those hosts are all validated here, so an invalid
    /// one refuses the sync before any registration changes. A stored mirror
    /// that no longer validates is skipped and reported as a failure.
    pub(super) fn git_candidates(
        &self,
        name: &str,
        source: GitCatalogSource,
        registered: bool,
        hosts: Option<&[CatalogHost]>,
    ) -> Result<GitCandidates> {
        if let Some(hosts) = hosts {
            return followed_candidates(name, hosts);
        }
        source.validate()?;
        let primary = CatalogHost::from(&source);
        let mut sources = vec![source];
        let mut failures = Vec::new();
        if registered {
            for mirror in self.stored_mirrors(name)? {
                let Some(candidate) = mirror.git_source() else {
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
        Ok(GitCandidates {
            primary,
            sources,
            failures,
        })
    }
}

fn followed_candidates(name: &str, hosts: &[CatalogHost]) -> Result<GitCandidates> {
    let mut sources = Vec::new();
    for host in hosts {
        let Some(candidate) = host.git_source() else {
            continue;
        };
        candidate
            .validate()
            .with_context(|| format!("invalid Git host {}", host.label()))?;
        if !sources.contains(&candidate) {
            sources.push(candidate);
        }
    }
    let Some(primary) = sources.first().cloned() else {
        bail!("the signed record of catalog {name} names no Git host");
    };
    Ok(GitCandidates {
        primary: CatalogHost::from(&primary),
        sources,
        failures: Vec::new(),
    })
}
