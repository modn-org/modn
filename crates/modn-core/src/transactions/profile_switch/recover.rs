//! Recovery of an interrupted profile switch.
//!
//! Delegates witnessed `.old` / `.tmp` transitions to `witness.rs` without
//! fabricating dummy `JournalFile` rows, and prunes created parent directories
//! on pending rollback.

use super::super::journal::{Journal, JournalFile, Roots};
use super::super::override_recovery::OverrideWitness;
use super::super::witness::{recover_create, recover_replace, WitnessSlots};
use crate::state::{recorded_root, RootKind, Store};
use anyhow::{bail, Result};
use std::collections::BTreeMap;

/// Recover one interrupted profile switch.
pub(crate) fn recover_switch(store: &Store, journal: &Journal, roots: &Roots) -> Result<()> {
    let overrides = store.pending_overrides(&journal.id)?;
    let roots = resolve_roots(store, journal, roots, &overrides)?;
    if journal.status == "committed" {
        for (ordinal, old) in &overrides {
            let root = RootKind::from_label(&old.root).unwrap_or(RootKind::Game);
            let dest = roots.target(root, &old.destination)?;
            recover_replace(
                &journal.id,
                "committed",
                WitnessSlots::Override,
                "profile switch",
                &dest,
                *ordinal,
                &old.blake3,
                None,
            )?;
        }
        for file in &journal.files {
            if overrides.contains_key(&file.ordinal) {
                continue;
            }
            let dest = roots.target(file.root, &file.destination)?;
            recover_create(
                &journal.id,
                "committed",
                WitnessSlots::Override,
                "profile switch",
                &dest,
                file.ordinal,
                &file.blake3,
            )?;
        }
        return Ok(());
    }
    if journal.status != "pending" {
        bail!("unknown transaction state for {}", journal.id);
    }
    for file in journal.files.iter().rev() {
        let dest = roots.target(file.root, &file.destination)?;
        match overrides.get(&file.ordinal) {
            Some(old) => {
                check_match(&journal.id, file, old)?;
                recover_replace(
                    &journal.id,
                    "pending",
                    WitnessSlots::Override,
                    "profile switch",
                    &dest,
                    file.ordinal,
                    &old.blake3,
                    Some(&file.blake3),
                )?;
            }
            None => recover_create(
                &journal.id,
                "pending",
                WitnessSlots::Override,
                "profile switch",
                &dest,
                file.ordinal,
                &file.blake3,
            )?,
        }
    }
    for (ordinal, old) in &overrides {
        if file_at(journal, *ordinal).is_some() {
            continue;
        }
        let root = RootKind::from_label(&old.root).unwrap_or(RootKind::Game);
        let dest = roots.target(root, &old.destination)?;
        recover_replace(
            &journal.id,
            "pending",
            WitnessSlots::Override,
            "profile switch",
            &dest,
            *ordinal,
            &old.blake3,
            None,
        )?;
    }
    store.remove_journal_directories(&roots, &journal.id)?;
    Ok(())
}

/// Resolve the content root when only a removal names it.
fn resolve_roots(
    store: &Store,
    journal: &Journal,
    roots: &Roots,
    overrides: &BTreeMap<usize, OverrideWitness>,
) -> Result<Roots> {
    let needs_content = journal
        .files
        .iter()
        .any(|file| file.root == RootKind::Content)
        || overrides
            .values()
            .any(|old| RootKind::from_label(&old.root) == Some(RootKind::Content));
    let content = if needs_content && roots.content.is_none() {
        recorded_root(&store.connection, &journal.game, RootKind::Content)?
    } else {
        roots.content.clone()
    };
    Ok(Roots {
        game: roots.game.clone(),
        content,
    })
}

fn file_at(journal: &Journal, ordinal: usize) -> Option<&JournalFile> {
    journal.files.iter().find(|file| file.ordinal == ordinal)
}

fn check_match(id: &str, file: &JournalFile, old: &OverrideWitness) -> Result<()> {
    if old.root != file.root.label() || old.destination != file.destination {
        bail!("transaction {id} override witness does not match its file");
    }
    Ok(())
}
