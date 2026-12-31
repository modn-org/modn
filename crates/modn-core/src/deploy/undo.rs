use super::manifest::{snapshot_file, DeployChangeAction, DeployFileChange, SnapshotManifest};
use super::operation::{self, BeginDeploy, DeployOperation};
use super::snapshot;
use super::GeneratedFileRecord;
use crate::error::{code_of, coded, ErrorCode};
use crate::history::{HistoryKind, HistoryOperation};
use crate::state::Store;
use crate::transactions::journal::JournalAction;
use crate::transactions::undo::ensure_undo_target;
use crate::transactions::{lock_store, ownership_key};
use anyhow::Result;
use serde::Serialize;
use std::collections::BTreeMap;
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
/// the target is not a deploy, an output changed after the deploy, or a file
/// would come back beside another spelling of its name,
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
        let target_dir = self.state_root.join(&target.id);
        let mut operation = DeployOperation::begin(
            self,
            &BeginDeploy {
                action: JournalAction::DeployRestore,
                game_id: &target.game_id,
                installation: &target.installation,
                tool: "undo",
                args: &[],
                outputs: &manifest.outputs,
            },
        )?;
        match restore_and_commit(&mut operation, &target_dir, target, &manifest, &changes) {
            Ok(undo_changed) => {
                let undo_id = operation.into_manifest().id;
                self.committed_operation = Some(undo_id);
                Ok(undo_changed)
            }
            Err(error) => Err(abort_undo(operation, error)),
        }
    }
}

fn restore_and_commit(
    operation: &mut DeployOperation<'_>,
    target_dir: &Path,
    target: &HistoryOperation,
    manifest: &SnapshotManifest,
    changes: &[DeployFileChange],
) -> Result<Vec<DeployFileChange>> {
    snapshot::restore_undo(target_dir, &target.installation)?;
    let undo_changed = invert_changes(manifest, changes)?;
    let generated = undo_generated_rows(
        &operation.manifest().generated_before,
        &manifest.generated_before,
        &undo_changed,
    );
    operation.commit(&undo_changed, &generated, Some(&target.id))?;
    Ok(undo_changed)
}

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

fn refuse_managed_overlap(
    store: &Store,
    target: &HistoryOperation,
    changes: &[DeployFileChange],
) -> Result<()> {
    let managed = operation::managed_file_keys(&store.connection, &target.installation)?;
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

fn undo_generated_rows(
    current: &[GeneratedFileRecord],
    before_target: &[GeneratedFileRecord],
    changed: &[DeployFileChange],
) -> Vec<GeneratedFileRecord> {
    let by_key =
        |records: &[GeneratedFileRecord]| -> BTreeMap<(String, String), GeneratedFileRecord> {
            records
                .iter()
                .map(|record| {
                    (
                        (record.root.clone(), ownership_key(&record.relative_path)),
                        record.clone(),
                    )
                })
                .collect()
        };
    let mut next = by_key(current);
    let before = by_key(before_target);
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
    next.into_values().collect()
}

fn abort_undo(operation: DeployOperation<'_>, error: anyhow::Error) -> anyhow::Error {
    match operation.roll_back() {
        Ok(rollback) => match rollback.cleanup {
            Ok(()) => error,
            Err(cleanup) => coded(
                code_of(&error).unwrap_or(ErrorCode::DeployFailed),
                format!("{error:#}; undo cleanup failed: {cleanup:#}"),
            ),
        },
        Err(rollback) => coded(
            ErrorCode::DeployFailed,
            format!(
                "{error:#}; cannot roll back the undo: {rollback:#}; \
                 the snapshot and pending journal are kept for 'modn recover'"
            ),
        ),
    }
}
