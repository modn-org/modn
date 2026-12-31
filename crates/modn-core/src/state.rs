use crate::buckets::PackageSource;
use crate::manager_roots::ManagerRoots;
use crate::progress::OperationControl;
use anyhow::{bail, Context, Result};
use fs2::FileExt;
use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::path::{Component, Path, PathBuf};

/// Persisted registration for a single game installation.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[non_exhaustive]
pub struct GameInstallation {
    pub game_id: String,
    pub path: PathBuf,
    pub source: String,
}

/// Manager-owned state; never stored inside a game's installation directory.
pub struct Store {
    pub(crate) connection: Connection,
    pub(crate) state_root: PathBuf,
    pub(crate) control: OperationControl,
    pub(crate) history: Option<crate::history::HistoryContext>,
    pub(crate) committed_operation: Option<String>,
    pub(crate) approvals: crate::approval::ApprovalStage,
}

impl Store {
    /// Report the progress of later operations to `control` and let its
    /// token cancel them before their commit point.
    ///
    /// Install, update, stack install and uninstall use it. A new store
    /// uses [`OperationControl::default`], which reports nothing.
    pub fn set_control(&mut self, control: OperationControl) {
        self.control = control;
    }

    /// Open the manager-owned SQLite database and initialize its schema.
    ///
    /// A schema 10 database is copied to `state.sqlite.schema-10.backup`
    /// beside it and then changed to the current schema in one transaction.
    ///
    /// # Errors
    ///
    /// Returns an error for any other schema version, and for a schema 10
    /// database that has an unfinished transaction. The database does not
    /// change in these cases.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_writable(path, false)
    }

    /// Open the database to call [`Store::recover`].
    ///
    /// It is [`Store::open`], except that a schema 10 database with an
    /// unfinished transaction opens and keeps its schema. The next
    /// [`Store::open`] after the recovery changes the schema.
    ///
    /// # Errors
    ///
    /// Returns an error when the database cannot be opened or uses another
    /// schema version.
    pub fn open_for_recovery(path: &Path) -> Result<Self> {
        Self::open_writable(path, true)
    }

    fn open_writable(path: &Path, recovering: bool) -> Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create state directory {}", parent.display()))?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.with_file_name(".schema.lock"))?;
        FileExt::lock_exclusive(&lock)?;
        let mut connection = Connection::open(path)
            .with_context(|| format!("cannot open state database {}", path.display()))?;
        // Test stores reopen on the same OS image after a simulated crash, so
        // skipping SQLite's per-commit flush changes no test outcome.
        #[cfg(test)]
        connection.execute_batch("PRAGMA synchronous = OFF")?;
        let existing_state: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master
             WHERE type='table' AND name NOT LIKE 'sqlite_%')",
            [],
            |row| row.get(0),
        )?;
        let state_root = path
            .parent()
            .context("missing state parent")?
            .canonicalize()?;
        if existing_state {
            if migrate::is_needed(&connection)? {
                if recovering {
                    schema::validate_layout(&connection, path, migrate::FROM)?;
                    if migrate::has_unfinished(&connection)? {
                        return Ok(Self::with(connection, state_root));
                    }
                }
                migrate::database(&mut connection, path)?;
            }
            schema::validate_package_schema(&connection, path)?;
        }
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ddl::create(&tx)?;
        if !existing_state {
            tx.pragma_update(None, "user_version", roots::SCHEMA_VERSION)?;
        }
        migrate_ownership_keys(&tx)?;
        crate::approval::ensure_schema(&tx)?;
        ensure_history_undoes(&tx)?;
        crate::history::ensure_release_schema(&tx)?;
        tx.commit()?;
        let store = Self::with(connection, state_root);
        store.release_settings_on_open()?;
        Ok(store)
    }

    fn with(connection: Connection, state_root: PathBuf) -> Self {
        Self {
            connection,
            state_root,
            control: OperationControl::default(),
            history: None,
            committed_operation: None,
            approvals: crate::approval::ApprovalStage::default(),
        }
    }

    /// Open an in-memory database with the current schema and no registrations.
    ///
    /// Use it to report on an installation before any state database exists.
    /// It creates no directory, schema lock or database file.
    pub fn open_empty_in_memory(state_root: &Path) -> Result<Self> {
        let mut connection = Connection::open_in_memory()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ddl::create(&tx)?;
        tx.pragma_update(None, "user_version", roots::SCHEMA_VERSION)?;
        crate::approval::ensure_schema(&tx)?;
        ensure_history_undoes(&tx)?;
        crate::history::ensure_release_schema(&tx)?;
        tx.commit()?;
        Ok(Self::with(connection, state_root.to_path_buf()))
    }

    pub(crate) fn planning_copy(&self) -> Result<Self> {
        let connection = migrate::copy_to_memory(&self.connection)?;
        Ok(Self::with(connection, self.state_root.clone()))
    }

    /// Read existing registrations without creating or migrating manager state.
    ///
    /// A schema 10 database is read through a copy in memory that has the
    /// current schema. The file does not change, except that SQLite rolls back
    /// a commit that a stopped process left half written. A copy also leaves
    /// out each settings file that the player changed, as the next write does.
    pub fn open_readonly(path: &Path) -> Result<Self> {
        let lock = File::open(path.with_file_name(".schema.lock")).with_context(|| {
            format!(
                "cannot read state database {}: its schema lock is missing",
                path.display()
            )
        })?;
        FileExt::lock_shared(&lock)?;
        let mut connection = readonly::open(path)
            .with_context(|| format!("cannot read existing state database {}", path.display()))?;
        if migrate::is_needed(&connection)? {
            connection = migrate::in_memory(&connection, path)?;
        }
        schema::validate_package_schema(&connection, path)?;
        let state_root = path
            .parent()
            .context("missing state parent")?
            .canonicalize()?;
        let mut store = Self::with(connection, state_root);
        if !store.changed_settings()?.is_empty() {
            store.connection = migrate::copy_to_memory(&store.connection)?;
            store.forget_settings(&store.changed_settings()?)?;
            store.connection.pragma_update(None, "query_only", true)?;
        }
        Ok(store)
    }

    /// Register a game installation using its runtime Lua validation policy.
    pub fn add_game(
        &self,
        roots: &ManagerRoots,
        game_id: &str,
        path: &Path,
        source: &str,
    ) -> Result<GameInstallation> {
        let selection = crate::game_modules::ModuleSelection::resolve(roots, game_id)?;
        let path = crate::discovery::validate_installation_for(&selection, path)?;
        let path_text = path.to_str().context("game path must be valid UTF-8")?;
        let tx = self.connection.unchecked_transaction()?;
        roots::record_root(&tx, &path, roots::RootKind::Game, &path)?;
        profiles::ensure_profile(&tx, &path)?;
        tx.execute(
            "INSERT INTO game_installations (game_id, path, source)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(game_id, path) DO UPDATE SET source=excluded.source",
            params![game_id, path_text, source],
        )?;
        tx.commit()?;
        Ok(GameInstallation {
            game_id: game_id.into(),
            path,
            source: source.into(),
        })
    }

    /// Unregister one installation without deleting any game files or ownership evidence.
    ///
    /// Refuses missing or ambiguous identities and any managed or pending work.
    pub fn remove_game(&mut self, game_id: &str, path: Option<&Path>) -> Result<GameInstallation> {
        let _guard = crate::transactions::lock_store(self)?;
        let registered = self.list()?;
        let chosen = path.map(canonicalize_removal_path).transpose()?;
        let matches: Vec<_> = registered
            .into_iter()
            .filter(|entry| {
                entry.game_id == game_id && chosen.as_ref().is_none_or(|path| &entry.path == path)
            })
            .collect();
        let entry = match matches.as_slice() {
            [entry] => entry.clone(),
            [] => bail!("no registered installation for {game_id}"),
            _ => bail!("multiple installations registered for {game_id}; specify --path"),
        };
        let path_text = entry
            .path
            .to_str()
            .context("registered game path must be UTF-8")?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let managed: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM managed_packages WHERE game_path=?1)",
            [path_text],
            |row| row.get(0),
        )?;
        let pending: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pending_transactions WHERE game_path=?1)
                 OR EXISTS(SELECT 1 FROM pending_stacks WHERE game_path=?1)",
            [path_text],
            |row| row.get(0),
        )?;
        if managed || pending {
            bail!("cannot unregister game with managed packages or pending transactions; uninstall or recover first");
        }
        for table in ["created_directories", "settings_folders"] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE game_path=?1"),
                [path_text],
            )?;
        }
        if tx.execute(
            "DELETE FROM game_installations WHERE game_id=?1 AND path=?2",
            params![entry.game_id, path_text],
        )? != 1
        {
            bail!("game registration changed; retry");
        }
        tx.execute(
            "DELETE FROM installation_roots WHERE game_path=?1
             AND NOT EXISTS(SELECT 1 FROM game_installations WHERE path=?1)",
            [path_text],
        )?;
        tx.commit()?;
        Ok(entry)
    }

    /// List persisted game registrations, ordered by game and path.
    pub fn list(&self) -> Result<Vec<GameInstallation>> {
        let mut statement = self.connection.prepare(
            "SELECT game_id, path, source FROM game_installations ORDER BY game_id, path",
        )?;
        let installations = statement
            .query_map([], |row| {
                Ok(GameInstallation {
                    game_id: row.get(0)?,
                    path: PathBuf::from(row.get::<_, String>(1)?),
                    source: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(installations)
    }

    /// Lowercase BLAKE3 digests of the archives that Modn still needs, across
    /// every registered game.
    ///
    /// They belong to installed packages, to pending transactions, and to
    /// releases that an undo restores and that Modn cannot download again.
    pub fn active_archive_digests(&self) -> Result<std::collections::BTreeSet<String>> {
        let mut statement = self.connection.prepare(
            "SELECT archive_blake3 FROM managed_packages WHERE archive_blake3 IS NOT NULL
             UNION
             SELECT archive_blake3 FROM pending_transactions WHERE archive_blake3 IS NOT NULL",
        )?;
        let mut digests = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let restorable = self
            .history(None)?
            .into_iter()
            .flat_map(|operation| operation.packages)
            .filter_map(|package| package.release_before)
            .filter(|release| {
                !matches!(
                    release.source,
                    Some(PackageSource::Https { .. } | PackageSource::GithubRelease { .. })
                )
            });
        digests.extend(restorable.filter_map(|release| release.archive_blake3));
        Ok(digests
            .iter()
            .map(|digest| digest.strip_prefix("blake3:").unwrap_or(digest))
            .filter(|digest| !digest.is_empty())
            .map(str::to_ascii_lowercase)
            .collect())
    }
}

// Canonicalize the nearest existing parent when an uninstalled game folder
// no longer exists. Windows canonical paths may use a verbatim-drive prefix,
// while callers normally supply C:\\... . No missing path is created.
fn canonicalize_removal_path(path: &Path) -> Result<PathBuf> {
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        bail!("game removal path must not contain parent-directory components");
    }
    let mut current = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut missing = Vec::new();
    loop {
        match current.canonicalize() {
            Ok(mut canonical) => {
                for component in missing.into_iter().rev() {
                    canonical.push(component);
                }
                return Ok(canonical);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let name = current
                    .file_name()
                    .context("invalid missing game directory")?;
                missing.push(name.to_os_string());
                current = current
                    .parent()
                    .context("cannot resolve game directory")?
                    .to_path_buf();
            }
            Err(error) => return Err(error.into()),
        }
    }
}

fn migrate_ownership_keys(connection: &Connection) -> Result<()> {
    use std::collections::BTreeMap;

    for table in [
        "managed_files",
        "managed_directories",
        "created_directories",
    ] {
        let path_key = if table == "created_directories" {
            crate::transactions::directory_candidate_key
        } else {
            crate::transactions::ownership_key
        };
        let mut query = connection.prepare(&format!(
            "SELECT game_path, root, path_key, relative_path FROM {table}
             ORDER BY game_path, root, path_key"
        ))?;
        let rows = query
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut keys = BTreeMap::new();
        for (game, root, _, relative) in &rows {
            let key = path_key(relative);
            if let Some(previous) = keys.insert((game, root, key), relative) {
                bail!("ownership key migration collision in {table} for game {game}: {previous:?} and {relative:?}; no ownership record changed");
            }
        }
        for (game, root, old_key, relative) in rows {
            let key = path_key(&relative);
            if key != old_key {
                connection.execute(
                    &format!(
                        "UPDATE {table} SET path_key=?1
                         WHERE game_path=?2 AND root=?3 AND path_key=?4"
                    ),
                    params![key, game, root, old_key],
                )?;
            }
        }
    }
    Ok(())
}

fn ensure_history_undoes(connection: &Connection) -> Result<()> {
    let present: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('history_operations') WHERE name='undoes')",
        [],
        |row| row.get(0),
    )?;
    if !present {
        connection.execute_batch("ALTER TABLE history_operations ADD COLUMN undoes TEXT;")?;
    }
    Ok(())
}

mod ddl;
mod migrate;
pub(crate) mod profiles;
mod readonly;
mod roots;
mod schema;
#[cfg(test)]
pub(crate) use roots::tests::{link_directory, unlink_directory};
pub(crate) use roots::{
    check_root, is_recorded, record_root, recorded_root, resolve_root, RootKind,
};
pub(crate) use schema::has_table;

#[cfg(test)]
mod tests;
