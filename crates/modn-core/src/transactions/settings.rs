use crate::integrity::verify_generated;
use crate::planning::InstallPlan;
use crate::scan::IntegrityStatus;
use crate::state::{RootKind, Store};
use anyhow::Result;
use fs2::FileExt;
use rusqlite::{params, Connection};
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

const SETTLE: Duration = Duration::from_millis(250);

pub(crate) fn meets_folders(folders: &[String], directory: &str) -> bool {
    let directory = format!("{}/", super::ownership_key(directory));
    folders.iter().any(|folder| {
        let folder = format!("{}/", super::ownership_key(folder));
        folder.starts_with(&directory) || directory.starts_with(&folder)
    })
}

pub(crate) fn in_folders(folders: &[String], destination: &str) -> bool {
    let key = super::ownership_key(destination);
    folders
        .iter()
        .any(|folder| key.starts_with(&format!("{}/", super::ownership_key(folder))))
}

fn has_folder_table(connection: &Connection) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master
         WHERE type='table' AND name='settings_folders')",
        [],
        |row| row.get(0),
    )
}

pub(super) fn recorded_folders(connection: &Connection, game: &str) -> Result<Vec<String>> {
    if !has_folder_table(connection)? {
        return Ok(Vec::new());
    }
    let mut query = connection
        .prepare("SELECT relative_path FROM settings_folders WHERE game_path=?1 ORDER BY rowid")?;
    let folders = query
        .query_map([game], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(folders)
}

impl InstallPlan {
    /// Whether a plan that restores a release has the `recorded` files, as
    /// `(root, destination)`.
    ///
    /// A settings file can have changed hands since the record: the player
    /// keeps a changed file, and gets a deleted one back.
    #[must_use]
    pub fn matches_record(&self, recorded: &BTreeSet<(&str, &str)>) -> bool {
        let game = RootKind::Game.label();
        let planned = self
            .operations
            .iter()
            .map(|file| (file.root.as_str(), file.destination.as_str()))
            .collect();
        let kept = |destination: &str| self.kept_settings.iter().any(|kept| kept == destination);
        recorded
            .difference(&planned)
            .all(|&(root, destination)| root == game && kept(destination))
            && planned.difference(recorded).all(|&(root, destination)| {
                root == game && in_folders(&self.settings_folders, destination)
            })
    }
}

struct ManagedSettings {
    key: String,
    changed: bool,
}

impl Store {
    pub(super) fn record_settings_folders(&self, game: &Path, folders: &[String]) -> Result<()> {
        let game = game.to_string_lossy();
        if recorded_folders(&self.connection, &game)? == folders {
            return Ok(());
        }
        let tx = self.connection.unchecked_transaction()?;
        tx.execute("DELETE FROM settings_folders WHERE game_path=?1", [&game])?;
        for folder in folders {
            tx.execute(
                "INSERT INTO settings_folders(game_path,relative_path) VALUES (?1,?2)",
                params![game, folder],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn unchanged_settings(
        &self,
        game: &Path,
        folders: &[String],
    ) -> Result<BTreeSet<String>> {
        let mut unchanged = super::planned::removed(self)?;
        unchanged.extend(
            self.managed_settings(&game.to_string_lossy(), folders)?
                .into_iter()
                .filter(|file| !file.changed)
                .map(|file| file.key),
        );
        Ok(unchanged)
    }

    pub(crate) fn changed_settings(&self) -> Result<Vec<(String, String)>> {
        if self.has_unfinished()? {
            return Ok(Vec::new());
        }
        self.changed_files()
    }

    fn changed_files(&self) -> Result<Vec<(String, String)>> {
        if !has_folder_table(&self.connection)? {
            return Ok(Vec::new());
        }
        let mut query = self
            .connection
            .prepare("SELECT DISTINCT game_path FROM settings_folders")?;
        let games = query
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut changed = Vec::new();
        for game in games {
            let folders = recorded_folders(&self.connection, &game)?;
            for file in self.managed_settings(&game, &folders)? {
                if file.changed {
                    changed.push((game.clone(), file.key));
                }
            }
        }
        Ok(changed)
    }

    fn managed_settings(&self, game: &str, folders: &[String]) -> Result<Vec<ManagedSettings>> {
        if folders.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = self.connection.prepare(
            "SELECT path_key, relative_path, blake3, bytes FROM managed_files
             WHERE game_path=?1 AND root=?2",
        )?;
        let rows = query
            .query_map(params![game, RootKind::Game.label()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .filter(|(_, destination, ..)| in_folders(folders, destination))
            .map(|(key, destination, blake3, bytes)| {
                let bytes = bytes.try_into()?;
                let changed = blake3 != super::planned::NOT_WRITTEN
                    && verify_generated(Path::new(game), &destination, bytes, &blake3)
                        == IntegrityStatus::Modified;
                Ok(ManagedSettings { key, changed })
            })
            .collect()
    }

    pub(crate) fn release_changed_settings(&self) -> Result<()> {
        self.release(self.changed_settings()?)
    }

    pub(super) fn release_before_stacks(&self) -> Result<()> {
        self.release(self.changed_files()?)
    }

    fn release(&self, mut changed: Vec<(String, String)>) -> Result<()> {
        while !changed.is_empty() {
            std::thread::sleep(SETTLE);
            let (settled, new): (Vec<_>, Vec<_>) = self
                .changed_files()?
                .into_iter()
                .partition(|file| changed.contains(file));
            self.forget_settings(&settled)?;
            changed = new;
        }
        Ok(())
    }

    pub(crate) fn forget_settings(&self, files: &[(String, String)]) -> Result<()> {
        let tx = self.connection.unchecked_transaction()?;
        for (game, key) in files {
            for table in ["managed_files", "file_claims"] {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE game_path=?1 AND root=?2 AND path_key=?3"),
                    params![game, RootKind::Game.label(), key],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn release_settings_on_open(&self) -> Result<()> {
        if self.changed_settings()?.is_empty() {
            return Ok(());
        }
        let lock = super::journal::lock_file(self)?;
        if FileExt::try_lock_exclusive(&lock).is_ok() {
            self.release_changed_settings()?;
        }
        Ok(())
    }

    pub(crate) fn owns_nothing(&self, package_id: &str) -> Result<bool> {
        Ok(self.connection.query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM managed_files WHERE package_id=?1)
                AND NOT EXISTS(SELECT 1 FROM file_claims WHERE package_id=?1)",
            [package_id],
            |row| row.get(0),
        )?)
    }
}
