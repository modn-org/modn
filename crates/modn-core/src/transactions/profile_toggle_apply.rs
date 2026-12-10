//! Execution, commit and recovery of a profile enable, disable or priority apply.
//!
//! Bytes are staged and verified before the journal appears. Execution keeps
//! the old bytes in a `.tmp` witness and the new bytes in a `.restore` witness
//! until the SQLite commit, recording created parent directories through
//! `created_dirs::create_parents`. Recovery delegates to `witness.rs`.

use super::journal::{digest, restore_path, temp_path, Journal, JournalFile, Roots};
use super::profile_toggle::{active_profile_id, PreparedToggle, ProfileToggle};
use super::restore::{self, StagedRestore};
use super::witness::{recover_create, recover_replace, remove_witness, WitnessSlots};
use crate::state::Store;
use anyhow::{bail, Context, Result};
use rusqlite::params;
use std::collections::BTreeMap;
use std::fs;
use tempfile::Builder;

/// Typed journal action for profile materialization (replacing empty-package sentinels).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ProfileJournalAction {
    Toggle,
    Apply,
}

impl ProfileJournalAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Toggle => "profile_toggle",
            Self::Apply => "profile_apply",
        }
    }
}

/// Stage, place and commit a checked profile toggle.
pub(super) fn execute_toggle(
    store: &mut Store,
    prepared: PreparedToggle,
    fault: Option<super::install::Fault>,
) -> Result<ProfileToggle> {
    let package = prepared.toggle.package.clone();
    let committed_package = package.clone();
    let profile_id = prepared.profile_id.clone();
    let enabled = prepared.toggle.enabled;
    execute_prepared(
        store,
        &prepared,
        ProfileJournalAction::Toggle,
        &package,
        fault,
        move |store, id| commit_toggle(store, id, &profile_id, &committed_package, enabled),
    )?;
    Ok(prepared.toggle)
}

/// Stage, place and commit one checked set of changes with a typed journal
/// action and commit step. The witnesses and recovery rules are shared by
/// profile toggles and profile applies.
pub(super) fn execute_prepared<F>(
    store: &mut Store,
    prepared: &PreparedToggle,
    action: ProfileJournalAction,
    package: &str,
    fault: Option<super::install::Fault>,
    commit: F,
) -> Result<()>
where
    F: FnOnce(&mut Store, &str) -> Result<()>,
{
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
        let Some(candidate) = &entry.new_bytes else {
            continue;
        };
        fs::create_dir_all(&restore_dir)?;
        let archive = entry
            .archive
            .as_deref()
            .context("planned profile change archive is missing")?;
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
    store.insert_journal(
        &id,
        action.as_str(),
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
        if matches!(fault, Some(super::install::Fault::CrashAfter(_))) {
            return Err(err);
        }
        if let Err(recovery_error) = store.recover_locked() {
            bail!(
                "{err:#}; profile change recovery incomplete: {recovery_error:#}; run 'modn recover'"
            );
        }
        return Err(err);
    }
    if let Err(err) = commit(store, &id) {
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
    prepared: &PreparedToggle,
    restores: &BTreeMap<usize, StagedRestore>,
    id: &str,
    fault: Option<super::install::Fault>,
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
    prepared: &PreparedToggle,
    entry: &super::profile_toggle::ToggleEntry,
    restores: &BTreeMap<usize, StagedRestore>,
    id: &str,
) -> Result<()> {
    if entry.file.blake3.is_empty() {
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
    if entry.file.blake3.is_empty() {
        if fs::symlink_metadata(&target).is_ok() {
            return Err(anyhow::anyhow!(
                "PROFILE_DRIFT: an unmanaged file appeared at {}; preserve it and run 'modn doctor'",
                target.display()
            ));
        }
    } else {
        let meta = fs::symlink_metadata(&target).with_context(|| {
            format!(
                "PROFILE_DRIFT: managed file is missing during the profile toggle; run 'modn doctor': {}",
                target.display()
            )
        })?;
        if !meta.is_file() || meta.file_type().is_symlink() || digest(&target)? != entry.file.blake3
        {
            bail!(
                "PROFILE_DRIFT: managed file changed during the profile toggle; run 'modn doctor': {}",
                target.display()
            );
        }
        let temp = temp_path(&target, id, entry.file.ordinal)?;
        if !super::witness::keep(&target, &temp, &entry.file.blake3)? {
            bail!(
                "PROFILE_DRIFT: managed file changed while it was backed up: {}",
                target.display()
            );
        }
        fs::remove_file(&target)?;
    }
    if let Some(restore) = restores.get(&entry.file.ordinal) {
        let witness = restore_path(&target, id, entry.file.ordinal)?;
        super::witness::place_restore(
            &restore.staged,
            &witness,
            &target,
            restore.candidate.bytes,
            &restore.candidate.blake3,
        )?;
    }
    Ok(())
}

pub(super) fn commit_toggle(
    store: &mut Store,
    id: &str,
    profile_id: &str,
    package: &str,
    enabled: bool,
) -> Result<()> {
    let files = store.toggle_journal_files(id)?;
    let restores = restore::pending_restores(store, id)?;
    let game = store_game(store, id)?;
    let active = active_profile_id(store, &game)?;
    let tx = store.connection.transaction()?;
    apply_winners(&tx, &files, &restores, &active, Some(package))?;
    let updated = tx.execute(
        "UPDATE profile_packages SET enabled=?1 WHERE profile_id=?2 AND package_id=?3",
        params![enabled, profile_id, package],
    )?;
    if updated != 1 {
        bail!("profile membership changed while the toggle committed; run 'modn doctor'");
    }
    super::created_dirs::commit(&tx, id, &game, None)?;
    let committed = tx.execute(
        "UPDATE pending_transactions SET status='committed' WHERE id=?1 AND status='pending'",
        [id],
    )?;
    if committed != 1 {
        bail!("profile toggle journal {id} is no longer pending; run 'modn recover'");
    }
    tx.commit()?;
    Ok(())
}

/// Commit a profile apply journal: its winner rows and, when given, the new
/// ranks, in one SQLite transaction.
pub(super) fn commit_apply(
    store: &mut Store,
    id: &str,
    profile_id: &str,
    ranks: Option<&[String]>,
) -> Result<()> {
    let files = store.toggle_journal_files(id)?;
    let restores = restore::pending_restores(store, id)?;
    let game = store_game(store, id)?;
    let active = active_profile_id(store, &game)?;
    let tx = store.connection.transaction()?;
    apply_winners(&tx, &files, &restores, &active, None)?;
    if let Some(ranks) = ranks {
        write_ranks(&tx, profile_id, ranks)?;
    }
    super::created_dirs::commit(&tx, id, &game, None)?;
    let committed = tx.execute(
        "UPDATE pending_transactions SET status='committed' WHERE id=?1 AND status='pending'",
        [id],
    )?;
    if committed != 1 {
        bail!("profile apply journal {id} is no longer pending; run 'modn recover'");
    }
    tx.commit()?;
    Ok(())
}

pub(super) fn apply_winners(
    tx: &rusqlite::Transaction<'_>,
    files: &[super::profile_toggle::CommitFile],
    restores: &BTreeMap<usize, super::restore::PendingRestore>,
    active: &str,
    removing: Option<&str>,
) -> Result<()> {
    for file in files {
        if let Some(restore) = restores.get(&file.ordinal) {
            if file.blake3.is_empty() {
                tx.execute(
                    "INSERT INTO managed_files
                     (game_path,root,path_key,relative_path,package_id,blake3,bytes,profile_id,archive_entry)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![
                        file.game_path,
                        file.root,
                        file.path_key,
                        file.relative_path,
                        restore.package_id,
                        restore.blake3,
                        restore.bytes as i64,
                        active,
                        restore.archive_entry
                    ],
                )
                .with_context(|| {
                    format!(
                        "profile change created file {} already has a winner row",
                        file.relative_path
                    )
                })?;
            } else {
                let updated = tx.execute(
                    "UPDATE managed_files
                     SET package_id=?1, blake3=?2, bytes=?3, archive_entry=?4
                     WHERE game_path=?5 AND root=?6 AND path_key=?7 AND blake3=?8 AND package_id<>?1",
                    params![
                        restore.package_id,
                        restore.blake3,
                        restore.bytes as i64,
                        restore.archive_entry,
                        file.game_path,
                        file.root,
                        file.path_key,
                        file.blake3
                    ],
                )?;
                if updated != 1 {
                    bail!(
                        "profile change winner row changed for {}; run 'modn doctor'",
                        file.relative_path
                    );
                }
            }
        } else {
            let deleted = match removing {
                Some(package) => tx.execute(
                    "DELETE FROM managed_files
                     WHERE game_path=?1 AND root=?2 AND path_key=?3 AND package_id=?4",
                    params![file.game_path, file.root, file.path_key, package],
                )?,
                None => tx.execute(
                    "DELETE FROM managed_files
                     WHERE game_path=?1 AND root=?2 AND path_key=?3 AND blake3=?4",
                    params![file.game_path, file.root, file.path_key, file.blake3],
                )?,
            };
            if deleted != 1 {
                bail!(
                    "profile change winner row is missing for {}",
                    file.relative_path
                );
            }
        }
    }
    Ok(())
}

/// Write a contiguous rank order; rank 1 is the winner.
pub(super) fn write_ranks(
    tx: &rusqlite::Transaction<'_>,
    profile_id: &str,
    order: &[String],
) -> Result<()> {
    tx.execute(
        "UPDATE profile_packages SET priority=priority+1000000 WHERE profile_id=?1",
        [profile_id],
    )?;
    let count = i64::try_from(order.len()).context("profile has too many packages to rank")?;
    for (index, member) in order.iter().enumerate() {
        let index = i64::try_from(index).context("profile has too many packages to rank")?;
        let updated = tx.execute(
            "UPDATE profile_packages SET priority=?1
             WHERE profile_id=?2 AND package_id=?3",
            params![count - 1 - index, profile_id, member],
        )?;
        if updated != 1 {
            bail!("profile membership changed while reordering; retry");
        }
    }
    Ok(())
}

fn store_game(store: &Store, id: &str) -> Result<std::path::PathBuf> {
    let game: String = store.connection.query_row(
        "SELECT game_path FROM pending_transactions WHERE id=?1",
        [id],
        |row| row.get(0),
    )?;
    Ok(game.into())
}

/// Recover one interrupted profile toggle or profile apply.
pub(super) fn recover_toggle(store: &Store, journal: &Journal, roots: &Roots) -> Result<()> {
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
