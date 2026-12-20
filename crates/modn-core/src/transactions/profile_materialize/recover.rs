use super::super::journal::{restore_path, Journal, Roots};
use super::super::restore;
use super::super::witness::{recover_create, recover_replace, remove_witness, WitnessSlots};
use crate::state::Store;
use anyhow::{bail, Result};

pub(in crate::transactions) fn recover_materialization(
    store: &Store,
    journal: &Journal,
    roots: &Roots,
) -> Result<()> {
    if !matches!(journal.status.as_str(), "pending" | "committed") {
        bail!("unknown transaction state for {}", journal.id);
    }
    let restores = restore::pending_restores(store, &journal.id)?;
    for file in journal.files.iter().rev() {
        let dest = roots.target(file.root, &file.destination)?;
        if let Some(restore) = restores.get(&file.ordinal) {
            if file.blake3.is_empty() {
                recover_create(
                    &journal.id,
                    &journal.status,
                    WitnessSlots::Restore,
                    "profile toggle",
                    &dest,
                    file.ordinal,
                    &restore.blake3,
                )?;
            } else {
                recover_replace(
                    &journal.id,
                    &journal.status,
                    WitnessSlots::Restore,
                    "profile toggle",
                    &dest,
                    file.ordinal,
                    &file.blake3,
                    Some(&restore.blake3),
                )?;
            }
        } else if file.blake3.is_empty() {
            remove_witness(&restore_path(&dest, &journal.id, file.ordinal)?)?;
        } else {
            recover_replace(
                &journal.id,
                &journal.status,
                WitnessSlots::Restore,
                "profile toggle",
                &dest,
                file.ordinal,
                &file.blake3,
                None,
            )?;
        }
    }
    if journal.status == "pending" {
        store.remove_journal_directories(roots, &journal.id)?;
    }
    Ok(())
}
