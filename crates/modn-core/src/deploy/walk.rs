//! Link-checking walk of the declared deploy outputs.

use super::manifest::PathKey;
use super::paths::{resolve_target, root_base, unsafe_output};
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Every regular file and directory that exists below the declared outputs.
pub(super) struct CurrentState {
    pub(super) files: BTreeMap<PathKey, PathBuf>,
    pub(super) directories: BTreeSet<PathKey>,
}

/// One regular file inside a declared output.
pub(super) struct OutputFile {
    pub(super) root: String,
    pub(super) relative: String,
    pub(super) path: PathBuf,
}

/// Walk every declared output of `installation_root`.
///
/// Refuses a linked output, a linked entry, a non-directory output and any
/// entry that is not a regular file or directory.
pub(super) fn walk_declared(installation_root: &Path, outputs: &[String]) -> Result<CurrentState> {
    let mut state = CurrentState {
        files: BTreeMap::new(),
        directories: BTreeSet::new(),
    };
    for output in outputs {
        let base = root_base(installation_root, "game")?;
        let path = resolve_target(&base, output)?;
        match fs::symlink_metadata(&path) {
            Ok(metadata) if !metadata.is_dir() => {
                return Err(unsafe_output(output, "is not a directory"));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        }
        walk_entry("game", output, &path, &mut state)?;
    }
    Ok(state)
}

/// Every regular file inside the declared outputs, sorted by root and path.
pub(super) fn walk_output_files(
    installation_root: &Path,
    outputs: &[String],
) -> Result<Vec<OutputFile>> {
    let current = walk_declared(installation_root, outputs)?;
    Ok(current
        .files
        .into_iter()
        .map(|((root, relative), path)| OutputFile {
            root,
            relative,
            path,
        })
        .collect())
}

fn walk_entry(root: &str, relative: &str, path: &Path, state: &mut CurrentState) -> Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if is_link_or_reparse(&metadata) {
        return Err(unsafe_output(relative, "is a link or reparse point"));
    }
    if metadata.is_dir() {
        state
            .directories
            .insert((root.to_owned(), relative.to_owned()));
        let mut children = Vec::new();
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                return Err(unsafe_output(relative, "contains a name that is not UTF-8"));
            };
            children.push((name, entry.path()));
        }
        children.sort_by(|left, right| left.0.cmp(&right.0));
        for (name, child) in children {
            walk_entry(root, &format!("{relative}/{name}"), &child, state)?;
        }
    } else if metadata.is_file() {
        state
            .files
            .insert((root.to_owned(), relative.to_owned()), path.to_path_buf());
    } else {
        return Err(unsafe_output(
            relative,
            "is not a regular file or directory",
        ));
    }
    Ok(())
}

/// Whether metadata names a symbolic link or a Windows reparse point.
pub(super) fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}
