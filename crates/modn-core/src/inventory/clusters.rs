//! Group unmanaged files that were probably installed together.
//!
//! Files in one folder belong together unless their modification times are
//! far apart. Folders whose time spans touch join one cluster, because one
//! manual install often writes several mod folders at once. A cluster is a
//! read-only hint for adoption; it never grants ownership.

use crate::scan::{ScanReport, ScanRoot};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Two files closer in time than this many seconds can share a cluster.
pub const CLUSTER_WINDOW_SECONDS: u64 = 120;

/// One unmanaged file in a cluster.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ClusterFile {
    /// Root-relative path with `/` separators.
    pub relative_path: String,
    #[serde(skip_serializing_if = "is_game")]
    pub root: ScanRoot,
    pub bytes: u64,
    /// Modification time in seconds since the Unix epoch.
    pub modified: u64,
}

/// Unmanaged files that were probably installed together.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct FileCluster {
    /// The distinct parent folders, in path order.
    pub folders: Vec<String>,
    pub first_modified: u64,
    pub last_modified: u64,
    pub bytes: u64,
    /// The files, in path order.
    pub files: Vec<ClusterFile>,
}

fn is_game(root: &ScanRoot) -> bool {
    *root == ScanRoot::Game
}

/// Cluster the unmanaged files of `report`. Directories, managed entries,
/// generated deploy output and files whose metadata cannot be read are left
/// out.
#[must_use]
pub fn unmanaged_clusters(report: &ScanReport) -> Vec<FileCluster> {
    let mut by_folder: BTreeMap<(u8, String), Vec<ClusterFile>> = BTreeMap::new();
    for entry in report.unmanaged_entries() {
        let base = match entry.root {
            ScanRoot::Content => match &report.content_root {
                Some(root) => root.as_path(),
                None => continue,
            },
            _ => report.installation.as_path(),
        };
        let Some(file) = observe(base, &entry.relative_path, entry.root) else {
            continue;
        };
        let folder = match file.relative_path.rsplit_once('/') {
            Some((folder, _)) => folder.to_owned(),
            None => String::new(),
        };
        by_folder
            .entry((entry.root.order(), folder))
            .or_default()
            .push(file);
    }
    let mut groups: Vec<Vec<ClusterFile>> = Vec::new();
    for files in by_folder.into_values() {
        groups.extend(split_by_time(files));
    }
    let clusters = merge_touching(groups);
    let mut clusters: Vec<FileCluster> = clusters.into_iter().map(cluster).collect();
    clusters.sort_by(|a, b| {
        a.first_modified
            .cmp(&b.first_modified)
            .then_with(|| a.files[0].relative_path.cmp(&b.files[0].relative_path))
    });
    clusters
}

fn observe(base: &Path, relative: &Path, root: ScanRoot) -> Option<ClusterFile> {
    let metadata = std::fs::symlink_metadata(base.join(relative)).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let modified = metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(ClusterFile {
        relative_path: relative.to_string_lossy().replace('\\', "/"),
        root,
        bytes: metadata.len(),
        modified,
    })
}

/// Split one folder's files wherever the gap between neighbours in time
/// exceeds the window.
fn split_by_time(mut files: Vec<ClusterFile>) -> Vec<Vec<ClusterFile>> {
    files.sort_by(|a, b| {
        a.modified
            .cmp(&b.modified)
            .then_with(|| a.relative_path.cmp(&b.relative_path))
    });
    let mut groups: Vec<Vec<ClusterFile>> = Vec::new();
    for file in files {
        match groups.last_mut() {
            Some(group)
                if group.last().is_some_and(|last| {
                    file.modified - last.modified <= CLUSTER_WINDOW_SECONDS
                }) =>
            {
                group.push(file);
            }
            _ => groups.push(vec![file]),
        }
    }
    groups
}

/// Join groups whose time spans overlap or lie within the window.
fn merge_touching(mut groups: Vec<Vec<ClusterFile>>) -> Vec<Vec<ClusterFile>> {
    let span = |group: &[ClusterFile]| {
        let first = group.iter().map(|file| file.modified).min().unwrap_or(0);
        let last = group.iter().map(|file| file.modified).max().unwrap_or(0);
        (first, last)
    };
    groups.sort_by_key(|group| span(group));
    let mut merged: Vec<Vec<ClusterFile>> = Vec::new();
    for group in groups {
        let (first, _) = span(&group);
        match merged.last_mut() {
            Some(current) if first.saturating_sub(span(current).1) <= CLUSTER_WINDOW_SECONDS => {
                current.extend(group);
            }
            _ => merged.push(group),
        }
    }
    merged
}

fn cluster(mut files: Vec<ClusterFile>) -> FileCluster {
    files.sort_by(|a, b| {
        a.root
            .order()
            .cmp(&b.root.order())
            .then_with(|| a.relative_path.cmp(&b.relative_path))
    });
    let mut folders: Vec<String> = files
        .iter()
        .map(|file| match file.relative_path.rsplit_once('/') {
            Some((folder, _)) => folder.to_owned(),
            None => String::new(),
        })
        .collect();
    folders.dedup();
    folders.sort();
    folders.dedup();
    FileCluster {
        first_modified: files.iter().map(|file| file.modified).min().unwrap_or(0),
        last_modified: files.iter().map(|file| file.modified).max().unwrap_or(0),
        bytes: files.iter().map(|file| file.bytes).sum(),
        folders,
        files,
    }
}

#[cfg(test)]
#[path = "clusters_tests.rs"]
mod tests;
