use super::journal::{parse_root_kind, JournalFile, JournalStatus};
use super::witness::{recover_replace, remove_witness, WitnessSlots};
use crate::state::Store;
use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

pub(super) struct OverrideWitness {
    pub(super) root: String,
    pub(super) destination: String,
    pub(super) blake3: String,
}

impl Store {
    pub(super) fn pending_overrides(&self, id: &str) -> Result<BTreeMap<usize, OverrideWitness>> {
        let mut statement = self.connection.prepare(
            "SELECT ord, root, relative_path, blake3 FROM pending_overrides
             WHERE transaction_id=?1",
        )?;
        let rows = statement
            .query_map([id], |row| {
                Ok((
                    row.get::<_, i64>(0)? as usize,
                    OverrideWitness {
                        root: row.get(1)?,
                        destination: row.get(2)?,
                        blake3: row.get(3)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().collect())
    }
}

pub(super) fn recover_override(
    id: &str,
    status: JournalStatus,
    file: &JournalFile,
    old: &OverrideWitness,
    dest: &Path,
    never_linked: bool,
) -> Result<()> {
    if parse_root_kind(&old.root)? != file.root || old.destination != file.destination {
        bail!(
            "transaction {id} override witness does not match its file: {}",
            dest.display()
        );
    }
    if status == JournalStatus::Pending && never_linked {
        let backup = WitnessSlots::Override.backup(dest, id, file.ordinal)?;
        if original_still_in_place(dest, &backup)? {
            remove_witness(&WitnessSlots::Override.staged(dest, id, file.ordinal)?)?;
            return remove_witness(&backup);
        }
    }
    recover_replace(
        id,
        status,
        WitnessSlots::Override,
        "override",
        dest,
        file.ordinal,
        &old.blake3,
        Some(&file.blake3),
    )
}

fn original_still_in_place(dest: &Path, backup: &Path) -> Result<bool> {
    if !is_regular_file(dest)? {
        return Ok(false);
    }
    match fs::symlink_metadata(backup) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {
            Ok(same_file::is_same_file(dest, backup)?)
        }
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.into()),
    }
}

fn is_regular_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.is_file() && !meta.file_type().is_symlink()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}
