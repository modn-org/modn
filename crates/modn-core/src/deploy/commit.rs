//! Commit one successful deploy: generated-file rows, history and retention.
//!
//! The commit runs in one SQLite transaction and clears the pending journal in
//! the same transaction. The snapshot is kept for `modn undo`, and older deploy
//! snapshots of the same installation are pruned.

use super::manifest::{file_key, DeployChangeAction, DeployFileChange, SnapshotManifest};
use super::plan::DeployPlan;
use super::snapshot;
use super::walk::walk_output_files;
use crate::error::{coded, ErrorCode};
use crate::history::{self, HistoryFile, HistoryKind, HistoryOperation, HistoryPackage};
use crate::state::generated::{
    delete_pending_deploy, replace_generated_files, GeneratedFileRecord,
};
use crate::state::Store;
use crate::transactions::ownership_key;
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::File;
use std::io;
use std::path::Path;

/// The validated diff and generated records of one finished deploy.
pub(super) struct Prepared {
    pub(super) changed: Vec<DeployFileChange>,
    pub(super) generated: Vec<GeneratedFileRecord>,
}

struct AfterFile {
    blake3: String,
    bytes: u64,
}

/// Walk the declared outputs after the tool ran and compute the exact diff.
///
/// Refuses with [`ErrorCode::DeployOutputUnsafe`] when an output holds a link,
/// a non-regular entry or a path that overlaps a manager-owned file.
pub(super) fn prepare(
    store: &Store,
    plan: &DeployPlan,
    manifest: &SnapshotManifest,
) -> Result<Prepared> {
    let files = walk_output_files(&plan.installation, &plan.outputs)?;
    let mut after: BTreeMap<(String, String), AfterFile> = BTreeMap::new();
    for file in files {
        let (blake3, bytes) = digest_file(&file.path)
            .with_context(|| format!("cannot digest {}", file.path.display()))?;
        after.insert((file.root, file.relative), AfterFile { blake3, bytes });
    }
    let before: BTreeMap<(String, String), String> = manifest
        .files
        .iter()
        .map(|file| (file_key(file), file.blake3.clone()))
        .collect();
    let mut changed = Vec::new();
    for ((root, path), file) in &after {
        match before.get(&(root.clone(), path.clone())) {
            None => changed.push(DeployFileChange {
                root: root.clone(),
                path: path.clone(),
                action: DeployChangeAction::Created,
                blake3_before: None,
                blake3_after: Some(file.blake3.clone()),
                bytes_after: Some(file.bytes),
            }),
            Some(previous) if *previous != file.blake3 => changed.push(DeployFileChange {
                root: root.clone(),
                path: path.clone(),
                action: DeployChangeAction::Replaced,
                blake3_before: Some(previous.clone()),
                blake3_after: Some(file.blake3.clone()),
                bytes_after: Some(file.bytes),
            }),
            Some(_) => {}
        }
    }
    for ((root, path), blake3) in &before {
        if !after.contains_key(&(root.clone(), path.clone())) {
            changed.push(DeployFileChange {
                root: root.clone(),
                path: path.clone(),
                action: DeployChangeAction::Deleted,
                blake3_before: Some(blake3.clone()),
                blake3_after: None,
                bytes_after: None,
            });
        }
    }
    refuse_managed_overlap(store, plan, &after, &changed)?;
    let generated = after
        .into_iter()
        .map(|((root, relative_path), file)| GeneratedFileRecord {
            root,
            relative_path,
            deploy_id: String::new(),
            blake3: file.blake3,
            bytes: file.bytes,
        })
        .collect();
    Ok(Prepared { changed, generated })
}

fn refuse_managed_overlap(
    store: &Store,
    plan: &DeployPlan,
    after: &BTreeMap<(String, String), AfterFile>,
    changed: &[DeployFileChange],
) -> Result<()> {
    let managed: BTreeSet<(String, String)> = store
        .managed_file_keys(&plan.installation)?
        .into_iter()
        .collect();
    let mut touched: BTreeSet<(String, String)> = BTreeSet::new();
    for (root, path) in after.keys() {
        touched.insert((root.clone(), ownership_key(path)));
    }
    for change in changed {
        touched.insert((change.root.clone(), ownership_key(&change.path)));
    }
    if let Some((root, key)) = managed.intersection(&touched).next() {
        return Err(coded(
            ErrorCode::DeployOutputUnsafe,
            format!(
                "DEPLOY_OUTPUT_UNSAFE: deploy output {root}:{key} overlaps a manager-owned file; the pre-run state was restored"
            ),
        ));
    }
    Ok(())
}

/// Record the diff and commit the generated rows, history and journal cleanup.
///
/// `operation_id` is stamped on every generated row so the newest deploy owns
/// them, and the same ID names the kept snapshot.
pub(super) fn commit(
    store: &Store,
    plan: &DeployPlan,
    operation_id: &str,
    snapshot_dir: &Path,
    prepared: Prepared,
) -> Result<Vec<DeployFileChange>> {
    snapshot::record_changed(snapshot_dir, &prepared.changed)?;
    let operation = history_operation(plan, operation_id, &prepared.changed);
    let generated: Vec<GeneratedFileRecord> = prepared
        .generated
        .into_iter()
        .map(|record| GeneratedFileRecord {
            deploy_id: operation_id.to_owned(),
            ..record
        })
        .collect();
    let tx = store.connection.unchecked_transaction()?;
    replace_generated_files(&tx, &plan.installation, &generated)?;
    history::insert(&tx, &operation)?;
    delete_pending_deploy(&tx, operation_id)?;
    tx.execute(
        "DELETE FROM pending_transactions WHERE id=?1",
        [operation_id],
    )?;
    tx.commit()?;
    let _ = prune_deploy_snapshots(store, &plan.installation);
    Ok(prepared.changed)
}

fn history_operation(
    plan: &DeployPlan,
    operation_id: &str,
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
        id: operation_id.to_owned(),
        kind: HistoryKind::Deploy,
        game_id: plan.game_id.clone(),
        installation: plan.installation.clone(),
        recorded_at: String::new(),
        packages: vec![HistoryPackage {
            mod_id: "deploy".to_owned(),
            package_id_before: None,
            package_id_after: None,
            release_before: None,
            release_after: None,
            files,
        }],
        undoes: None,
    }
}

/// Delete deploy snapshots of `installation` beyond the newest three records.
pub(super) fn prune_deploy_snapshots(store: &Store, installation: &Path) -> Result<usize> {
    let mut statement = store.connection.prepare(
        "SELECT id FROM history_operations
         WHERE kind='deploy' AND installation=?1
         ORDER BY seq DESC LIMIT 3",
    )?;
    let mut keep: HashSet<String> = HashSet::new();
    let rows = statement.query_map([installation.to_string_lossy().as_ref()], |row| {
        row.get::<_, String>(0)
    })?;
    for id in rows {
        keep.insert(id?);
    }
    snapshot::prune(&store.state_root, installation, &keep)
}

fn digest_file(path: &Path) -> io::Result<(String, u64)> {
    let mut reader = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let bytes = io::copy(&mut reader, &mut hasher)?;
    Ok((hasher.finalize().to_hex().to_string(), bytes))
}
