use super::{Files, Snapshot};
use crate::history::HistoryContext;
use crate::transactions::catalog_tests::{plan_into, reference, Fixture};
use crate::transactions::install::Fault;
use crate::transactions::{CatalogRelease, ManagedPackage, NativeInjectorPolicy};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

pub(super) struct World {
    pub(super) fixture: Fixture,
    pub(super) archives: TempDir,
}

impl World {
    pub(super) fn new() -> Self {
        let mut fixture = Fixture::new();
        let game = fixture.game.clone();
        fixture
            .store
            .set_history_context(HistoryContext::new("test-game", game));
        Self {
            fixture,
            archives: tempfile::tempdir().expect("archives"),
        }
    }

    pub(super) fn archive(&self, name: &str, files: Files<'_>) -> PathBuf {
        let path = self.archives.path().join(format!("{name}.zip"));
        let mut zip = zip::ZipWriter::new(File::create(&path).expect("zip"));
        for (file, contents) in files {
            zip.start_file(format!("pack/{file}"), SimpleFileOptions::default())
                .expect("entry");
            zip.write_all(contents.as_bytes()).expect("bytes");
        }
        zip.finish().expect("finish");
        let cache = self.fixture.store.state_root.join("cache");
        fs::create_dir_all(&cache).expect("cache");
        fs::copy(&path, self.cached(name)).expect("cache entry");
        path
    }

    pub(super) fn cached(&self, name: &str) -> PathBuf {
        self.fixture
            .store
            .state_root
            .join("cache")
            .join(format!("test-game#{name}#1.0#0000000.zip"))
    }

    pub(super) fn install(&mut self, mod_id: &str, files: Files<'_>) -> ManagedPackage {
        let archive = self.archive(mod_id, files);
        self.fixture
            .install_release(&archive, CatalogRelease::new(reference(mod_id), Vec::new()))
            .expect("install")
    }

    pub(super) fn update(
        &mut self,
        old: &ManagedPackage,
        mod_id: &str,
        files: Files<'_>,
        fault: Option<Fault>,
    ) -> anyhow::Result<ManagedPackage> {
        let archive = self.archive(&format!("{mod_id}-next"), files);
        self.update_from(old, mod_id, &archive, fault)
    }

    pub(super) fn update_from(
        &mut self,
        old: &ManagedPackage,
        mod_id: &str,
        archive: &Path,
        fault: Option<Fault>,
    ) -> anyhow::Result<ManagedPackage> {
        let game = self.fixture.game.clone();
        let proposal = plan_into(&game, archive, "addons");
        self.fixture.store.update_inner(
            &game,
            &old.id,
            archive,
            &proposal,
            &CatalogRelease::new(reference(mod_id), Vec::new()),
            &[],
            NativeInjectorPolicy::Refuse,
            fault,
        )
    }

    pub(super) fn rows(&self, table: &str) -> Vec<[String; 5]> {
        let mut statement = self
            .fixture
            .store
            .connection
            .prepare(&format!(
                "SELECT relative_path, package_id, blake3, archive_entry, CAST(bytes AS TEXT)
                 FROM {table} ORDER BY relative_path, package_id"
            ))
            .expect("rows");
        statement
            .query_map([], |row| {
                Ok([
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ])
            })
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("read")
    }

    pub(super) fn tree(&self) -> BTreeMap<String, String> {
        fs::read_dir(self.fixture.game.join("addons"))
            .map(|entries| {
                entries
                    .map(|entry| {
                        let entry = entry.expect("entry");
                        (
                            entry.file_name().to_string_lossy().into_owned(),
                            fs::read_to_string(entry.path()).expect("text"),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        (
            self.tree(),
            self.rows("managed_files"),
            self.rows("file_claims"),
        )
    }

    pub(super) fn winner(&self, file: &str) -> Option<String> {
        self.rows("managed_files")
            .into_iter()
            .find(|row| row[0] == format!("addons/{file}"))
            .map(|row| row[1].clone())
    }

    pub(super) fn assert_tree(&self, expected: Files<'_>) {
        let expected = expected
            .iter()
            .map(|(name, contents)| ((*name).to_owned(), (*contents).to_owned()))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(self.tree(), expected);
        for [path, _, digest, _, _] in self.rows("managed_files") {
            let bytes = fs::read(self.fixture.game.join(&path)).expect("winner on disk");
            assert_eq!(blake3::hash(&bytes).to_hex().to_string(), digest, "{path}");
        }
        assert!(self.fixture.store.pending().expect("pending").is_empty());
    }
}
