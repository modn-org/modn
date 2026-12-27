use super::archives::ResolvedArchives;
use super::order::OrderedRelease;
use crate::state::Store;
use crate::transactions::{CatalogDependency, DependencyState};
use anyhow::Result;
use std::path::Path;

#[derive(Debug)]
pub(super) struct ResolvedDependencies {
    pub(super) states: Vec<Option<DependencyState>>,
    pub(super) installing: Vec<usize>,
}

pub(super) fn resolve(
    order: &[OrderedRelease],
    archives: &ResolvedArchives,
    store: Option<&Store>,
    installation: &Path,
) -> Result<ResolvedDependencies> {
    let (_, dependencies) = order
        .split_last()
        .expect("install order holds the selected release");
    let required: Vec<CatalogDependency> = dependencies
        .iter()
        .zip(&archives.releases)
        .map(|(ordered, archive)| {
            CatalogDependency::with_digest(ordered.package.reference(), archive.digest.clone())
        })
        .collect();
    let states = match store {
        Some(store) => store.dependency_states(installation, &required)?,
        None => vec![DependencyState::Missing; required.len()],
    };
    let mut installing: Vec<usize> = states
        .iter()
        .enumerate()
        .filter(|(_, state)| matches!(state, DependencyState::Missing))
        .map(|(index, _)| index)
        .collect();
    installing.push(dependencies.len());
    Ok(ResolvedDependencies {
        states: states.into_iter().map(Some).chain([None]).collect(),
        installing,
    })
}
