use super::{PackageManifest, PackageSource};
use crate::transactions::ManagedPackage;

#[derive(Clone, Copy)]
enum Identity<'a> {
    Archive(&'a str),
    Commit(&'a str),
    Unknown,
}

fn source_identity(manifest: &PackageManifest) -> Identity<'_> {
    match manifest.primary_source() {
        PackageSource::Git { commit, .. } => Identity::Commit(commit),
        _ => manifest.pin().map_or(Identity::Unknown, Identity::Archive),
    }
}

fn listed_git_commit<'a>(
    manifest: &'a PackageManifest,
    recorded: &PackageSource,
) -> Option<&'a str> {
    let PackageSource::Git { repository, .. } = recorded else {
        return None;
    };
    manifest.sources.iter().find_map(|source| match source {
        PackageSource::Git {
            repository: listed,
            commit,
        } if listed == repository => Some(commit.as_str()),
        _ => None,
    })
}

fn target_identity<'a>(manifest: &'a PackageManifest, installed: &ManagedPackage) -> Identity<'a> {
    installed
        .source
        .as_ref()
        .and_then(|source| listed_git_commit(manifest, source))
        .map_or_else(|| source_identity(manifest), Identity::Commit)
}

fn installed_identity(package: &ManagedPackage) -> Identity<'_> {
    match &package.source {
        Some(PackageSource::Git { commit, .. }) => Identity::Commit(commit),
        _ => Identity::Archive(&package.archive_blake3),
    }
}

pub(crate) fn same_release(installed: &ManagedPackage, target: &PackageManifest) -> bool {
    match (
        installed_identity(installed),
        target_identity(target, installed),
    ) {
        (Identity::Archive(installed), Identity::Archive(target))
        | (Identity::Commit(installed), Identity::Commit(target)) => installed == target,
        _ => false,
    }
}
