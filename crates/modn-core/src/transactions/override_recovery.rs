//! Recovery of an install that replaces a lower-priority managed file.
//!
//! Delegates the witnessed `.old` / `.tmp` state machine to `witness.rs`.

use super::journal::{parse_root_kind, JournalFile};
use super::witness::{recover_replace, WitnessSlots};
use crate::state::Store;
use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::path::Path;

/// The previous owner's bytes for one file of an interrupted override.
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

/// Recover one file of an interrupted override: undo an uncommitted
/// replacement, or keep a committed one and remove its witnesses.
pub(super) fn recover_override(
    id: &str,
    status: &str,
    file: &JournalFile,
    old: &OverrideWitness,
    dest: &Path,
) -> Result<()> {
    if parse_root_kind(&old.root)? != file.root || old.destination != file.destination {
        bail!(
            "transaction {id} override witness does not match its file: {}",
            dest.display()
        );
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
