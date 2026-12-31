use crate::scan::{IntegrityStatus, OwnedFileCheck, ScanRoot};
use crate::state::{recorded_root, RootKind, Store};
use crate::transactions::ManagedPackage;
use anyhow::Result;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub(crate) struct FileRoots<'a> {
    pub(crate) game: &'a Path,
    pub(crate) content: Option<&'a Path>,
    pub(crate) content_unavailable: IntegrityStatus,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathState {
    Present,
    Missing,
    Unsafe,
    Unreadable,
}

pub(crate) struct DirectoryRootCheck {
    pub(crate) root: String,
    pub(crate) package_id: String,
    pub(crate) status: IntegrityStatus,
}

pub(crate) fn checked_path(
    root: &Path,
    relative: &str,
    expect_directory: bool,
) -> (PathState, PathBuf) {
    let mut current = root.to_path_buf();
    let parts: Vec<_> = relative.split('/').collect();
    if parts.is_empty()
        || parts.iter().any(|part| {
            part.is_empty()
                || *part == "."
                || *part == ".."
                || part.contains([':', '\\'])
                || part.chars().any(|c| c.is_control())
        })
    {
        return (PathState::Unsafe, current);
    }

    for (i, part) in parts.iter().enumerate() {
        current.push(part);
        let last = i + 1 == parts.len();
        let metadata = match fs::symlink_metadata(&current) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return (PathState::Missing, current);
            }
            Err(_) => return (PathState::Unreadable, current),
        };
        if metadata.file_type().is_symlink()
            || (last && metadata.is_dir() != expect_directory)
            || (!last && !metadata.is_dir())
        {
            return (PathState::Unsafe, current);
        }
        match current.canonicalize() {
            Ok(canonical) if canonical.starts_with(root) => {}
            Ok(_) => return (PathState::Unsafe, current),
            Err(_) => return (PathState::Unreadable, current),
        }
    }
    (PathState::Present, current)
}

fn verify_owned(
    root: &Path,
    relative: &str,
    expected_bytes: u64,
    expected_sha: &str,
) -> IntegrityStatus {
    let (status, path) = checked_path(root, relative, false);
    match status {
        PathState::Missing => return IntegrityStatus::Missing,
        PathState::Unsafe => return IntegrityStatus::Unsafe,
        PathState::Unreadable => return IntegrityStatus::Unreadable,
        PathState::Present => {}
    }
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(_) => return IntegrityStatus::Unreadable,
    };
    if !metadata.is_file() {
        return IntegrityStatus::Unsafe;
    }
    if metadata.len() != expected_bytes {
        return IntegrityStatus::Modified;
    }
    let input = match File::open(&path) {
        Ok(file) => file,
        Err(_) => return IntegrityStatus::Unreadable,
    };
    let mut hasher = blake3::Hasher::new();
    match io::copy(
        &mut input.take(expected_bytes.saturating_add(1)),
        &mut hasher,
    ) {
        Ok(read) if read == expected_bytes => {
            if hasher.finalize().to_hex().to_string() == expected_sha {
                IntegrityStatus::Intact
            } else {
                IntegrityStatus::Modified
            }
        }
        Ok(_) => IntegrityStatus::Modified,
        Err(_) => IntegrityStatus::Unreadable,
    }
}

pub(crate) fn verify_generated(
    root: &Path,
    relative: &str,
    expected_bytes: u64,
    expected_blake3: &str,
) -> IntegrityStatus {
    verify_owned(root, relative, expected_bytes, expected_blake3)
}

fn directory_root_checks(
    store: &Store,
    game: &Path,
    package: &ManagedPackage,
) -> Vec<DirectoryRootCheck> {
    package
        .directories
        .iter()
        .map(|root| {
            let (state, path) = checked_path(game, root, true);
            let status = match state {
                PathState::Present
                    if store.verified_managed_directory(&package.id, root, &path) =>
                {
                    IntegrityStatus::Present
                }
                PathState::Present | PathState::Unsafe => IntegrityStatus::Unsafe,
                PathState::Missing => IntegrityStatus::Missing,
                PathState::Unreadable => IntegrityStatus::Unreadable,
            };
            DirectoryRootCheck {
                root: root.clone(),
                package_id: package.id.clone(),
                status,
            }
        })
        .collect()
}

fn covering_root<'a>(
    roots: &'a [DirectoryRootCheck],
    destination: &str,
) -> Option<&'a DirectoryRootCheck> {
    roots
        .iter()
        .find(|check| destination.starts_with(&format!("{}/", check.root)))
}

pub(crate) fn owned_file_checks(
    store: &Store,
    roots: &FileRoots<'_>,
    packages: Vec<ManagedPackage>,
) -> (Vec<OwnedFileCheck>, Vec<DirectoryRootCheck>) {
    let mut owned_files = Vec::new();
    let mut directory_roots = Vec::new();
    for package in packages {
        let game_roots = directory_root_checks(store, roots.game, &package);
        for file in package.files {
            let (root, status) = match ScanRoot::from_label(&file.root) {
                Some(ScanRoot::Content) => {
                    let status = match roots.content {
                        Some(content) => {
                            verify_owned(content, &file.destination, file.bytes, &file.blake3)
                        }
                        None => roots.content_unavailable,
                    };
                    (ScanRoot::Content, status)
                }
                Some(ScanRoot::Game) => {
                    let status = match covering_root(&game_roots, &file.destination) {
                        Some(check) => check.status,
                        None => {
                            verify_owned(roots.game, &file.destination, file.bytes, &file.blake3)
                        }
                    };
                    (ScanRoot::Game, status)
                }
                None => (ScanRoot::Game, IntegrityStatus::Unsafe),
            };
            owned_files.push(OwnedFileCheck {
                package_id: package.id.clone(),
                root,
                relative_path: file.destination,
                status,
                expected_blake3: file.blake3,
                expected_bytes: file.bytes,
            });
        }
        directory_roots.extend(game_roots);
    }
    (owned_files, directory_roots)
}

pub(crate) fn usable_content_root(store: &Store, game: &Path) -> Result<Option<PathBuf>> {
    Ok(
        recorded_root(&store.connection, game, RootKind::Content)?.filter(|path| {
            fs::symlink_metadata(path)
                .is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink())
        }),
    )
}

pub(crate) fn package_intact(
    store: &Store,
    game: &Path,
    content: Option<&Path>,
    package: &ManagedPackage,
) -> bool {
    if package.files.is_empty() {
        return store.owns_nothing(&package.id).unwrap_or(false);
    }
    let game_roots = directory_root_checks(store, game, package);
    package.files.iter().all(|file| {
        let root = match ScanRoot::from_label(&file.root) {
            Some(ScanRoot::Content) => content,
            Some(ScanRoot::Game) => covering_root(&game_roots, &file.destination)
                .is_none_or(|check| check.status == IntegrityStatus::Present)
                .then_some(game),
            None => None,
        };
        root.is_some_and(|root| {
            verify_owned(root, &file.destination, file.bytes, &file.blake3)
                == IntegrityStatus::Intact
        })
    })
}
