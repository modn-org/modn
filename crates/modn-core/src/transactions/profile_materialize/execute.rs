use super::super::install::Fault;
use super::super::journal::{digest, restore_path, temp_path, JournalFile};
use super::super::restore::{self, StagedRestore};
use super::super::witness;
use super::types::{EntryEffect, MaterializeEntry, PreparedMaterialize};
use crate::state::Store;
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::fs;
use tempfile::Builder;

pub(in crate::transactions) fn execute_materialize(
    store: &mut Store,
    prepared: &PreparedMaterialize,
    fault: Option<Fault>,
) -> Result<()> {
    let staging = Builder::new()
        .prefix("txn-")
        .tempdir_in(&store.state_root)?;
    let id = staging
        .path()
        .file_name()
        .context("missing transaction id")?
        .to_string_lossy()
        .to_string();
    let restore_dir = staging.path().join("restore");
    let mut restores = BTreeMap::new();
    for entry in &prepared.entries {
        let Some((candidate, archive)) = entry.effect.new_bytes() else {
            continue;
        };
        fs::create_dir_all(&restore_dir)?;
        let staged =
            restore::stage_member(store, archive, candidate, &restore_dir, entry.file.ordinal)?;
        restores.insert(
            entry.file.ordinal,
            StagedRestore {
                candidate: candidate.clone(),
                staged,
            },
        );
    }
    let files: Vec<JournalFile> = prepared
        .entries
        .iter()
        .map(|entry| entry.file.clone())
        .collect();
    let (action, package) = prepared
        .write_back
        .journal()
        .context("profile change has no file journal")?;
    store.insert_journal(
        &id,
        action,
        &prepared.roots.game,
        package,
        None,
        &files,
        &[],
    )?;
    restore::record_restores(store, &id, &restores)?;
    let _ = staging.keep();
    let attempt = place(store, prepared, &restores, &id, fault);
    if let Err(err) = attempt {
        if matches!(fault, Some(Fault::CrashAfter(_))) {
            return Err(err);
        }
        if let Err(recovery_error) = store.recover_locked() {
            bail!(
                "{err:#}; profile change recovery incomplete: {recovery_error:#}; run 'modn recover'"
            );
        }
        return Err(err);
    }
    if let Err(err) = super::commit_materialize(store, &id, &prepared.write_back) {
        if let Err(recovery_error) = store.recover_locked() {
            bail!(
                "{err:#}; profile change recovery incomplete: {recovery_error:#}; run 'modn recover'"
            );
        }
        return Err(err);
    }
    store
        .recover_locked()
        .context("profile change committed; cleanup incomplete, run 'modn recover'")?;
    Ok(())
}

fn place(
    store: &mut Store,
    prepared: &PreparedMaterialize,
    restores: &BTreeMap<usize, StagedRestore>,
    id: &str,
    fault: Option<Fault>,
) -> Result<()> {
    for (index, entry) in prepared.entries.iter().enumerate() {
        place_one(store, prepared, entry, restores, id)?;
        if fault.is_some_and(|fault| fault.after_files() == index + 1) {
            bail!("injected profile toggle stop");
        }
    }
    Ok(())
}

fn place_one(
    store: &mut Store,
    prepared: &PreparedMaterialize,
    entry: &MaterializeEntry,
    restores: &BTreeMap<usize, StagedRestore>,
    id: &str,
) -> Result<()> {
    if matches!(&entry.effect, EntryEffect::Create { .. }) {
        store.create_parents(
            id,
            &prepared.roots,
            entry.file.root,
            &entry.file.destination,
        )?;
    }
    let target = prepared
        .roots
        .target(entry.file.root, &entry.file.destination)?;
    match &entry.effect {
        EntryEffect::Create { .. } => {
            if fs::symlink_metadata(&target).is_ok() {
                return Err(anyhow::anyhow!(
                    "PROFILE_DRIFT: an unmanaged file appeared at {}; preserve it and run 'modn doctor'",
                    target.display()
                ));
            }
        }
        EntryEffect::Replace { .. } | EntryEffect::Restore { .. } | EntryEffect::Remove => {
            let meta = fs::symlink_metadata(&target).with_context(|| {
                format!(
                    "PROFILE_DRIFT: managed file is missing during the profile toggle; run 'modn doctor': {}",
                    target.display()
                )
            })?;
            if !meta.is_file()
                || meta.file_type().is_symlink()
                || digest(&target)? != entry.file.blake3
            {
                bail!(
                    "PROFILE_DRIFT: managed file changed during the profile toggle; run 'modn doctor': {}",
                    target.display()
                );
            }
            let temp = temp_path(&target, id, entry.file.ordinal)?;
            if !witness::keep(&target, &temp, &entry.file.blake3)? {
                bail!(
                    "PROFILE_DRIFT: managed file changed while it was backed up: {}",
                    target.display()
                );
            }
            fs::remove_file(&target)?;
        }
    }
    if !matches!(&entry.effect, EntryEffect::Remove) {
        if let Some(restore) = restores.get(&entry.file.ordinal) {
            let witness = restore_path(&target, id, entry.file.ordinal)?;
            witness::place_restore(
                &restore.staged,
                &witness,
                &target,
                restore.candidate.bytes,
                &restore.candidate.blake3,
            )?;
        }
    }
    Ok(())
}
