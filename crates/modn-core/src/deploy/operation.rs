use super::manifest::{DeployFileChange, SnapshotManifest};
use super::snapshot;
use crate::error::{coded, ErrorCode};
use crate::history::{self, HistoryFile, HistoryKind, HistoryOperation, HistoryPackage};
use crate::state::Store;
use crate::transactions::journal::Journal;
use anyhow::Result;
use rusqlite::Connection;
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod records;

pub(super) use records::managed_file_keys;
pub(crate) use records::{
    insert_pending_deploy, replace_generated_files, GeneratedFileRecord, PendingDeployRecord,
};

#[derive(Clone, Copy)]
pub(super) enum DeployAction {
    Deploy,
    Restore,
}

impl DeployAction {
    const fn journal_label(self) -> &'static str {
        match self {
            Self::Deploy => "deploy",
            Self::Restore => "deploy_restore",
        }
    }
}

pub(super) struct BeginDeploy<'request> {
    pub(super) action: DeployAction,
    pub(super) game_id: &'request str,
    pub(super) installation: &'request Path,
    pub(super) tool: &'request str,
    pub(super) args: &'request [String],
    pub(super) outputs: &'request [String],
}

pub(super) struct DeployOperation<'store> {
    store: &'store mut Store,
    installation: PathBuf,
    snapshot_dir: PathBuf,
    manifest: SnapshotManifest,
}

pub(super) struct Rollback {
    pub(super) files_restored: usize,
    pub(super) cleanup: Result<()>,
}

impl<'store> DeployOperation<'store> {
    pub(super) fn begin(store: &'store mut Store, request: &BeginDeploy<'_>) -> Result<Self> {
        let generated_before = store.generated_files(request.installation)?;
        let snapshot_dir = snapshot::take(
            &store.state_root,
            "",
            request.game_id,
            request.installation,
            request.outputs,
            generated_before,
        )?;
        let manifest = snapshot::adopt_directory_id(&snapshot_dir)?;
        if let Err(error) = record_pending(store, request, &manifest.id) {
            let _ = remove_snapshot(&snapshot_dir);
            return Err(error);
        }
        Ok(Self {
            store,
            installation: request.installation.to_path_buf(),
            snapshot_dir,
            manifest,
        })
    }

    pub(super) fn manifest(&self) -> &SnapshotManifest {
        &self.manifest
    }

    pub(super) fn into_manifest(self) -> SnapshotManifest {
        self.manifest
    }

    pub(super) fn managed_file_keys(&self) -> Result<BTreeSet<(String, String)>> {
        managed_file_keys(&self.store.connection, &self.installation)
    }

    pub(super) fn commit(
        &mut self,
        changed: &[DeployFileChange],
        generated: &[GeneratedFileRecord],
        undoes: Option<&str>,
    ) -> Result<()> {
        snapshot::record_changed(&self.snapshot_dir, changed)?;
        let operation = self.history_operation(changed, undoes);
        let tx = self.store.connection.transaction()?;
        replace_generated_files(&tx, &self.installation, generated)?;
        history::insert(&tx, &operation)?;
        delete_journal(&tx, &self.manifest.id)?;
        tx.commit()?;
        let _ = prune_snapshots(self.store, &self.installation);
        Ok(())
    }

    pub(super) fn roll_back(self) -> Result<Rollback> {
        let summary = snapshot::restore_full(&self.snapshot_dir, &self.installation)?;
        let cleanup = discard_journal(self.store, &self.manifest.id)
            .and_then(|()| remove_snapshot(&self.snapshot_dir));
        Ok(Rollback {
            files_restored: summary.files_restored,
            cleanup,
        })
    }

    fn history_operation(
        &self,
        changed: &[DeployFileChange],
        undoes: Option<&str>,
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
            id: self.manifest.id.clone(),
            kind: HistoryKind::Deploy,
            game_id: self.manifest.game_id.clone(),
            installation: self.installation.clone(),
            recorded_at: String::new(),
            packages: vec![HistoryPackage {
                mod_id: "deploy".to_owned(),
                package_id_before: None,
                package_id_after: None,
                release_before: None,
                release_after: None,
                files,
            }],
            undoes: undoes.map(str::to_owned),
        }
    }
}

pub(crate) fn recover_pending(store: &Store, journal: &Journal) -> Result<()> {
    let pending =
        records::read_pending_deploy(&store.connection, &journal.id)?.ok_or_else(|| {
            coded(
                ErrorCode::DeployFailed,
                format!(
                    "DEPLOY_FAILED: transaction {} has no pending deploy record; \
                     preserve the state and repair it manually",
                    journal.id
                ),
            )
        })?;
    let snapshot_dir = store.state_root.join(&pending.snapshot);
    snapshot::restore_full(&snapshot_dir, &journal.game)?;
    Ok(())
}

fn record_pending(store: &mut Store, request: &BeginDeploy<'_>, id: &str) -> Result<()> {
    let tx = store.connection.transaction()?;
    tx.execute(
        "INSERT INTO pending_transactions
             (id, action, status, game_path, package_id, archive_blake3)
         VALUES (?1, ?2, 'pending', ?3, 'deploy', NULL)",
        rusqlite::params![
            id,
            request.action.journal_label(),
            request.installation.to_string_lossy().as_ref()
        ],
    )?;
    insert_pending_deploy(
        &tx,
        &PendingDeployRecord {
            transaction_id: id.to_owned(),
            snapshot: id.to_owned(),
            tool: request.tool.to_owned(),
            args: request.args.to_vec(),
            outputs: request.outputs.to_vec(),
        },
    )?;
    tx.commit()?;
    Ok(())
}

fn discard_journal(store: &mut Store, id: &str) -> Result<()> {
    let tx = store.connection.transaction()?;
    delete_journal(&tx, id)?;
    tx.commit()?;
    Ok(())
}

fn delete_journal(connection: &Connection, id: &str) -> Result<()> {
    records::delete_pending_deploy(connection, id)?;
    connection.execute("DELETE FROM pending_transactions WHERE id=?1", [id])?;
    Ok(())
}

fn prune_snapshots(store: &Store, installation: &Path) -> Result<usize> {
    let mut statement = store.connection.prepare(
        "SELECT id FROM history_operations
         WHERE kind='deploy' AND installation=?1
         ORDER BY seq DESC LIMIT 3",
    )?;
    let keep: HashSet<String> = statement
        .query_map([installation.to_string_lossy().as_ref()], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    snapshot::prune(&store.state_root, installation, &keep)
}

fn remove_snapshot(snapshot_dir: &Path) -> Result<()> {
    match fs::remove_dir_all(snapshot_dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}
