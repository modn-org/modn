//! Undo one committed deploy by restoring its recorded before-state.
//!
//! The undo snapshots the current outputs first, so the undo itself can be
//! undone. The restore runs through the pending journal, so a crash during an
//! undo is rolled back by `modn recover`.

use super::commit::prune_deploy_snapshots;
use super::manifest::{snapshot_file, DeployChangeAction, DeployFileChange, SnapshotManifest};
use super::snapshot;
use crate::error::{code_of, coded, ErrorCode};
use crate::history::{self, HistoryFile, HistoryKind, HistoryOperation, HistoryPackage};
use crate::state::generated::{
    delete_pending_deploy, insert_pending_deploy, list_generated_files, replace_generated_files,
    GeneratedFileRecord, PendingDeployRecord,
};
use crate::state::Store;
use crate::transactions::undo::ensure_undo_target;
use crate::transactions::{lock_store, ownership_key};
use anyhow::Result;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// What `modn undo` restores for one committed deploy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct DeployUndoPlan {
    /// History operation that the undo reverses.
    pub target_id: String,
    /// Registered game ID of the target operation.
    pub game_id: String,
    /// Canonical installation root of the target operation.
    pub installation: PathBuf,
    /// Paths the undo restores to their pre-deploy state.
    pub changes: Vec<DeployFileChange>,
}

/// Plan the undo of one committed deploy without changing disk or state.
///
/// # Errors
///
/// Returns [`ErrorCode::DeploySnapshotMissing`] when the snapshot is gone,
/// corrupt or has no committed change record, [`ErrorCode::UndoConflict`] when
/// the target is not a deploy or an output changed after the deploy,
/// [`ErrorCode::DeployOutputUnsafe`] when a recorded path no longer resolves
/// inside the installation, and [`ErrorCode::PendingTransaction`] when another
/// write is unfinished.
pub fn preview_undo_deploy(store: &Store, target: &HistoryOperation) -> Result<DeployUndoPlan> {
    store.ensure_idle()?;
    let (manifest, changes) = load_target(store, target)?;
    Ok(DeployUndoPlan {
        target_id: target.id.clone(),
        game_id: target.game_id.clone(),
        installation: target.installation.clone(),
        changes: invert_changes(&manifest, &changes)?,
    })
}

impl Store {
    /// Plan the undo of one committed deploy. See [`preview_undo_deploy`].
    ///
    /// # Errors
    ///
    /// Returns the same codes as [`preview_undo_deploy`].
    pub fn preview_undo_deploy(&self, target: &HistoryOperation) -> Result<DeployUndoPlan> {
        preview_undo_deploy(self, target)
    }

    /// Reverse one committed deploy by restoring its snapshot.
    ///
    /// The current outputs become the before-state of a new deploy record, so
    /// the undo is itself undoable. A failure after the restore starts rolls
    /// the outputs back to their pre-undo state.
    ///
    /// # Errors
    ///
    /// Returns the codes of [`preview_undo_deploy`], plus
    /// [`ErrorCode::DeployFailed`] when the restore cannot complete and the
    /// snapshot and pending journal are kept for `modn recover`.
    pub fn undo_deploy(&mut self, target: &HistoryOperation) -> Result<Vec<DeployFileChange>> {
        let _guard = lock_store(self)?;
        self.ensure_idle()?;
        let (manifest, changes) = load_target(self, target)?;
        refuse_managed_overlap(self, target, &changes)?;
        let generated_before = self.generated_files(&target.installation)?;
        let before_dir = snapshot::take(
            &self.state_root,
            "",
            &target.game_id,
            &target.installation,
            &manifest.outputs,
            generated_before,
        )?;
        let before_id = snapshot::adopt_directory_id(&before_dir)?;
        if let Err(error) = record_pending(self, &before_id, &manifest) {
            let _ = remove_snapshot(&before_dir);
            return Err(error);
        }
        let target_dir = self.state_root.join(&target.id);
        if let Err(error) = snapshot::restore_undo(&target_dir, &target.installation) {
            return Err(abort_undo(
                self,
                &before_id,
                &before_dir,
                &target.installation,
                error,
            ));
        }
        let undo_changed = match invert_changes(&manifest, &changes) {
            Ok(changed) => changed,
            Err(error) => {
                return Err(abort_undo(
                    self,
                    &before_id,
                    &before_dir,
                    &target.installation,
                    error,
                ));
            }
        };
        let committed = snapshot::record_changed(&before_dir, &undo_changed)
            .and_then(|()| commit_undo(self, target, &before_id, &undo_changed, &manifest));
        if let Err(error) = committed {
            return Err(abort_undo(
                self,
                &before_id,
                &before_dir,
                &target.installation,
                error,
            ));
        }
        self.committed_operation = Some(before_id);
        // Retention is best effort after the commit: a prune failure must not
        // roll back an undo that is already recorded in history.
        let _ = prune_deploy_snapshots(self, &target.installation);
        Ok(undo_changed)
    }
}

/// Validate the target and read the snapshot that its undo restores.
fn load_target(
    store: &Store,
    target: &HistoryOperation,
) -> Result<(SnapshotManifest, Vec<DeployFileChange>)> {
    if target.kind != HistoryKind::Deploy {
        return Err(coded(
            ErrorCode::UndoConflict,
            format!(
                "UNDO_CONFLICT: operation {} is a {} operation, not a deploy",
                target.id,
                target.kind.as_str()
            ),
        ));
    }
    ensure_undo_target(target)?;
    let snapshot_dir = store.state_root.join(&target.id);
    let manifest = snapshot::load_manifest(&snapshot_dir)?;
    let changes = manifest.changed.clone().ok_or_else(|| {
        coded(
            ErrorCode::DeploySnapshotMissing,
            format!(
                "deploy snapshot {} has no committed change record",
                snapshot_dir.display()
            ),
        )
    })?;
    snapshot::verify_undo_preconditions(&snapshot_dir, &target.installation)?;
    Ok((manifest, changes))
}

/// Refuse a recorded path that a managed package owns.
fn refuse_managed_overlap(
    store: &Store,
    target: &HistoryOperation,
    changes: &[DeployFileChange],
) -> Result<()> {
    let managed: BTreeSet<(String, String)> = store
        .managed_file_keys(&target.installation)?
        .into_iter()
        .collect();
    for change in changes {
        let key = (change.root.clone(), ownership_key(&change.path));
        if managed.contains(&key) {
            return Err(coded(
                ErrorCode::DeployOutputUnsafe,
                format!(
                    "DEPLOY_OUTPUT_UNSAFE: deploy output {}:{} overlaps a manager-owned file; \
                     no change made",
                    change.root, key.1
                ),
            ));
        }
    }
    Ok(())
}

/// Record the undo journal before the restore starts.
fn record_pending(store: &Store, before_id: &str, manifest: &SnapshotManifest) -> Result<()> {
    let pending = PendingDeployRecord {
        transaction_id: before_id.to_owned(),
        snapshot: before_id.to_owned(),
        tool: "undo".to_owned(),
        args: Vec::new(),
        outputs: manifest.outputs.clone(),
    };
    let tx = store.connection.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO pending_transactions
             (id, action, status, game_path, package_id, archive_blake3)
         VALUES (?1, 'deploy_restore', 'pending', ?2, 'deploy', NULL)",
        rusqlite::params![before_id, manifest.installation],
    )?;
    insert_pending_deploy(&tx, &pending)?;
    tx.commit()?;
    Ok(())
}

/// Express what the undo changed in the same convention as a deploy commit.
fn invert_changes(
    manifest: &SnapshotManifest,
    changes: &[DeployFileChange],
) -> Result<Vec<DeployFileChange>> {
    let mut inverted = Vec::with_capacity(changes.len());
    for change in changes {
        let (action, blake3_before, blake3_after, bytes_after) = match change.action {
            DeployChangeAction::Created => (
                DeployChangeAction::Deleted,
                change.blake3_after.clone(),
                None,
                None,
            ),
            DeployChangeAction::Deleted => (
                DeployChangeAction::Created,
                None,
                change.blake3_before.clone(),
                Some(snapshot_file(manifest, change)?.bytes),
            ),
            DeployChangeAction::Replaced => (
                DeployChangeAction::Replaced,
                change.blake3_after.clone(),
                change.blake3_before.clone(),
                Some(snapshot_file(manifest, change)?.bytes),
            ),
        };
        inverted.push(DeployFileChange {
            root: change.root.clone(),
            path: change.path.clone(),
            action,
            blake3_before,
            blake3_after,
            bytes_after,
        });
    }
    Ok(inverted)
}

/// Commit the restored generated rows and the undo history record.
fn commit_undo(
    store: &Store,
    target: &HistoryOperation,
    before_id: &str,
    changed: &[DeployFileChange],
    manifest: &SnapshotManifest,
) -> Result<()> {
    let operation = history_operation(target, before_id, changed);
    let tx = store.connection.unchecked_transaction()?;
    let next_rows = undo_generated_rows(&tx, target, changed, manifest)?;
    replace_generated_files(&tx, &target.installation, &next_rows)?;
    history::insert(&tx, &operation)?;
    delete_pending_deploy(&tx, before_id)?;
    tx.execute("DELETE FROM pending_transactions WHERE id=?1", [before_id])?;
    tx.commit()?;
    Ok(())
}

fn undo_generated_rows(
    connection: &rusqlite::Connection,
    target: &HistoryOperation,
    changed: &[DeployFileChange],
    manifest: &SnapshotManifest,
) -> Result<Vec<GeneratedFileRecord>> {
    let key_of =
        |record: &GeneratedFileRecord| (record.root.clone(), ownership_key(&record.relative_path));
    let mut next: BTreeMap<(String, String), GeneratedFileRecord> =
        list_generated_files(connection, &target.installation)?
            .into_iter()
            .map(|record| (key_of(&record), record))
            .collect();
    let before: BTreeMap<(String, String), GeneratedFileRecord> = manifest
        .generated_before
        .iter()
        .map(|record| (key_of(record), record.clone()))
        .collect();
    for change in changed {
        let key = (change.root.clone(), ownership_key(&change.path));
        match change.action {
            DeployChangeAction::Deleted => {
                next.remove(&key);
            }
            DeployChangeAction::Created | DeployChangeAction::Replaced => {
                if let Some(record) = before.get(&key) {
                    next.insert(key, record.clone());
                } else {
                    next.remove(&key);
                }
            }
        }
    }
    Ok(next.into_values().collect())
}

fn history_operation(
    target: &HistoryOperation,
    before_id: &str,
    changed: &[DeployFileChange],
) -> HistoryOperation {
    let files = changed
        .iter()
        .map(|change| HistoryFile {
            root: change.root.clone(),
            destination: change.path.clone(),
            digest_before: change.blake3_before.clone(),
            digest_after: change.blake3_after.clone(),
        })
        .collect();
    HistoryOperation {
        id: before_id.to_owned(),
        kind: HistoryKind::Deploy,
        game_id: target.game_id.clone(),
        installation: target.installation.clone(),
        recorded_at: String::new(),
        packages: vec![HistoryPackage {
            mod_id: "deploy".to_owned(),
            package_id_before: None,
            package_id_after: None,
            release_before: None,
            release_after: None,
            files,
        }],
        undoes: Some(target.id.clone()),
    }
}

/// Restore the pre-undo state, then clear the journal, or keep it for recovery.
fn abort_undo(
    store: &Store,
    before_id: &str,
    before_dir: &Path,
    installation: &Path,
    error: anyhow::Error,
) -> anyhow::Error {
    match snapshot::restore_full(before_dir, installation) {
        Ok(_) => {
            let cleanup =
                discard_pending(store, before_id).and_then(|()| remove_snapshot(before_dir));
            match cleanup {
                Ok(()) => error,
                Err(cleanup) => coded(
                    code_of(&error).unwrap_or(ErrorCode::DeployFailed),
                    format!("{error:#}; undo cleanup failed: {cleanup:#}"),
                ),
            }
        }
        Err(rollback) => coded(
            ErrorCode::DeployFailed,
            format!(
                "{error:#}; cannot roll back the undo: {rollback:#}; \
                 the snapshot and pending journal are kept for 'modn recover'"
            ),
        ),
    }
}

fn discard_pending(store: &Store, before_id: &str) -> Result<()> {
    let tx = store.connection.unchecked_transaction()?;
    delete_pending_deploy(&tx, before_id)?;
    tx.execute("DELETE FROM pending_transactions WHERE id=?1", [before_id])?;
    tx.commit()?;
    Ok(())
}

fn remove_snapshot(snapshot_dir: &Path) -> Result<()> {
    match fs::remove_dir_all(snapshot_dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}
