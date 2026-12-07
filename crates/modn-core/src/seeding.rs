//! The archives this PC seeds to peers, and the limits on seeding.
//!
//! Seeding is off by default. The seed folder keeps its own copy of each
//! seeded archive, so uninstall and `modn cache rm` leave it in place until
//! the user stops seeding it or its retention ends. Only an archive whose
//! catalog record sets `redistributable: true` can be seeded.

use crate::buckets::BucketPackage;
use crate::error::{coded, ErrorCode};
use crate::manager_roots::ManagerRoots;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod endpoint;
pub use endpoint::{seed_refresh_interval, seed_stop_requested};

const CONFIG_FILE: &str = "config.json";
const LIST_FILE: &str = "seeds.json";
const ARCHIVES: &str = "archives";
const SECRET_KEY_FILE: &str = "seed-secret.key";
const DEFAULT_RETAIN_DAYS: u32 = 30;
const DAY: u64 = 86_400;

/// The `seed.*` settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct SeedConfig {
    /// Whether this PC seeds now. Off until a `modn seed` succeeds.
    #[serde(default)]
    pub enabled: bool,
    /// Whether the user accepted what peers can see. `enabled` needs it, and
    /// turning seeding off leaves it true.
    #[serde(default)]
    pub disclosure_accepted: bool,
    /// The upload limit in bytes per second, or no limit.
    #[serde(default)]
    pub max_upload_rate: Option<u64>,
    /// Days that a seeded archive stays after its last upload, or after it
    /// was added when no peer took it. No value keeps every archive.
    #[serde(default = "default_retain_days")]
    pub retain_days: Option<u32>,
    /// The most bytes that all seeded archives may use, or no limit.
    #[serde(default)]
    pub quota: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredSeedConfig {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    disclosure_accepted: Option<bool>,
    #[serde(default)]
    max_upload_rate: Option<u64>,
    #[serde(default = "default_retain_days")]
    retain_days: Option<u32>,
    #[serde(default)]
    quota: Option<u64>,
}

impl<'de> Deserialize<'de> for SeedConfig {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stored = StoredSeedConfig::deserialize(deserializer)?;
        Ok(Self {
            enabled: stored.enabled,
            disclosure_accepted: stored.disclosure_accepted.unwrap_or(stored.enabled),
            max_upload_rate: stored.max_upload_rate,
            retain_days: stored.retain_days,
            quota: stored.quota,
        })
    }
}

fn default_retain_days() -> Option<u32> {
    Some(DEFAULT_RETAIN_DAYS)
}

impl Default for SeedConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            disclosure_accepted: false,
            max_upload_rate: None,
            retain_days: Some(DEFAULT_RETAIN_DAYS),
            quota: None,
        }
    }
}

/// One seeded archive.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[non_exhaustive]
pub struct SeededArchive {
    /// The catalog reference `bucket/game/mod`.
    pub reference: String,
    /// The release version.
    pub version: String,
    /// The BLAKE3 pin, which peers look up.
    pub blake3: String,
    /// The archive size in bytes.
    pub size: u64,
    /// When seeding started, in seconds since the Unix epoch.
    pub added: u64,
    /// When a peer last downloaded it, in seconds since the Unix epoch.
    #[serde(default)]
    pub last_upload: Option<u64>,
}

impl SeededArchive {
    fn last_activity(&self) -> u64 {
        self.last_upload.unwrap_or(self.added).max(self.added)
    }
}

/// The seed folder in the Modn profile.
#[derive(Clone, Debug)]
pub struct SeedStore {
    root: PathBuf,
    #[cfg(test)]
    fail_save: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl SeedStore {
    /// The seed folder of `roots`.
    #[must_use]
    pub fn new(roots: &ManagerRoots) -> Self {
        Self {
            root: roots.profile().join("seed"),
            #[cfg(test)]
            fail_save: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    /// The file that holds the seeding endpoint secret key. Downloads never
    /// use this key.
    #[must_use]
    pub fn secret_key_path(&self) -> PathBuf {
        self.root.join(SECRET_KEY_FILE)
    }

    /// The seeded copy of the archive with BLAKE3 `pin`.
    #[must_use]
    pub fn archive_path(&self, pin: &str) -> PathBuf {
        self.root.join(ARCHIVES).join(pin)
    }

    /// The saved settings, or the defaults.
    ///
    /// # Errors
    ///
    /// Returns an error when the settings file cannot be read or parsed.
    pub fn config(&self) -> Result<SeedConfig> {
        read_json(&self.root.join(CONFIG_FILE)).map(Option::unwrap_or_default)
    }

    /// Save `config`.
    ///
    /// # Errors
    ///
    /// Returns an error when the settings cannot be written.
    pub fn save_config(&self, config: &SeedConfig) -> Result<()> {
        write_json(&self.root.join(CONFIG_FILE), config)
    }

    /// The seeded archives.
    ///
    /// # Errors
    ///
    /// Returns an error when the list cannot be read or parsed.
    pub fn list(&self) -> Result<Vec<SeededArchive>> {
        read_json(&self.root.join(LIST_FILE)).map(Option::unwrap_or_default)
    }

    fn save_list(&self, list: &[SeededArchive]) -> Result<()> {
        #[cfg(test)]
        if self.fail_save.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(anyhow!("injected seed list save failure"));
        }
        write_json(&self.root.join(LIST_FILE), &list)
    }

    /// Make every later list save fail, for the rollback test.
    #[cfg(test)]
    pub(crate) fn fail_saves(&self) {
        self.fail_save
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Start seeding the verified `archive` of `release`.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::NotRedistributable`] for a release whose record
    /// does not allow redistribution, [`ErrorCode::SeedQuotaExceeded`] when
    /// the copy would pass the quota, and an error when the copy does not
    /// match the pin or cannot be written.
    pub fn add(
        &self,
        release: &BucketPackage,
        archive: &Path,
        now: SystemTime,
    ) -> Result<SeededArchive> {
        let reference = release.reference().to_string();
        if !release.package.redistributable {
            return Err(coded(
                ErrorCode::NotRedistributable,
                format!(
                    "{reference} {} does not set redistributable: true in its catalog record; Modn seeds only archives that their authors allow peers to share",
                    release.package.version
                ),
            ));
        }
        let pin = release
            .package
            .pin()
            .ok_or_else(|| anyhow!("{reference} has no BLAKE3 archive pin to seed"))?
            .to_owned();
        let mut list = self.list()?;
        if let Some(existing) = list.iter().find(|entry| entry.blake3 == pin) {
            return Ok(existing.clone());
        }
        let size = fs::metadata(archive)
            .with_context(|| format!("read {}", archive.display()))?
            .len();
        let used: u64 = list.iter().map(|entry| entry.size).sum();
        if let Some(quota) = self.config()?.quota {
            if used + size > quota {
                return Err(coded(
                    ErrorCode::SeedQuotaExceeded,
                    format!(
                        "seeding {reference} needs {size} bytes, but the seed quota of {quota} bytes has {} bytes left",
                        quota.saturating_sub(used)
                    ),
                ));
            }
        }
        copy_verified(archive, &self.archive_path(&pin), &pin)?;
        let entry = SeededArchive {
            reference,
            version: release.package.version.clone(),
            blake3: pin,
            size,
            added: unix(now),
            last_upload: None,
        };
        list.push(entry.clone());
        if let Err(error) = self.save_list(&list) {
            let _ = fs::remove_file(self.archive_path(&entry.blake3));
            return Err(error);
        }
        Ok(entry)
    }

    /// Stop seeding every archive of the mod `target`, given as a mod ID or
    /// as `bucket/game/mod`. Returns the archives it removed.
    ///
    /// # Errors
    ///
    /// Returns an error when the list or a seeded copy cannot be changed.
    pub fn stop(&self, target: &str) -> Result<Vec<SeededArchive>> {
        let (removed, kept): (Vec<_>, Vec<_>) = self
            .list()?
            .into_iter()
            .partition(|entry| matches_target(&entry.reference, target));
        self.remove(&removed, &kept)?;
        Ok(removed)
    }

    /// Drop the archives whose retention ended at `now`, and return them.
    /// Without a `retain_days` value it keeps every archive.
    ///
    /// # Errors
    ///
    /// Returns an error when the list or a seeded copy cannot be changed.
    pub fn prune(&self, now: SystemTime) -> Result<Vec<SeededArchive>> {
        let Some(days) = self.config()?.retain_days else {
            return Ok(Vec::new());
        };
        let limit = u64::from(days) * DAY;
        let now = unix(now);
        let (removed, kept): (Vec<_>, Vec<_>) = self
            .list()?
            .into_iter()
            .partition(|entry| now.saturating_sub(entry.last_activity()) > limit);
        self.remove(&removed, &kept)?;
        Ok(removed)
    }

    /// Record that a peer downloaded the archive with BLAKE3 `pin` at `now`.
    ///
    /// # Errors
    ///
    /// Returns an error when the list cannot be read or written.
    pub fn record_upload(&self, pin: &str, now: SystemTime) -> Result<()> {
        let mut list = self.list()?;
        let Some(entry) = list.iter_mut().find(|entry| entry.blake3 == pin) else {
            return Ok(());
        };
        entry.last_upload = Some(unix(now));
        self.save_list(&list)
    }

    fn remove(&self, removed: &[SeededArchive], kept: &[SeededArchive]) -> Result<()> {
        if removed.is_empty() {
            return Ok(());
        }
        for entry in removed {
            let path = self.archive_path(&entry.blake3);
            match fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(error).with_context(|| format!("remove {}", path.display()));
                }
                _ => {}
            }
        }
        self.save_list(kept)?;
        Ok(())
    }
}

fn matches_target(reference: &str, target: &str) -> bool {
    reference == target || reference.rsplit('/').next() == Some(target)
}

/// Seconds since the Unix epoch.
#[must_use]
pub fn unix(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn copy_verified(from: &Path, to: &Path, pin: &str) -> Result<()> {
    let folder = to
        .parent()
        .expect("a seeded copy lives in the archives folder");
    fs::create_dir_all(folder).with_context(|| format!("create {}", folder.display()))?;
    let mut staged = tempfile::NamedTempFile::new_in(folder)?;
    let mut source = fs::File::open(from).with_context(|| format!("open {}", from.display()))?;
    let mut hasher = blake3::Hasher::new();
    let mut tee = Tee {
        file: staged.as_file_mut(),
        hasher: &mut hasher,
    };
    std::io::copy(&mut source, &mut tee).with_context(|| format!("copy {}", from.display()))?;
    let actual = hasher.finalize().to_hex().to_string();
    if actual != pin {
        return Err(coded(
            ErrorCode::DigestMismatch,
            format!(
                "{} has BLAKE3 {actual}, but the release pins {pin}",
                from.display()
            ),
        ));
    }
    staged.as_file().sync_all()?;
    staged
        .persist(to)
        .map_err(|error| anyhow!("save {}: {}", to.display(), error.error))?;
    Ok(())
}

struct Tee<'a> {
    file: &'a mut fs::File,
    hasher: &'a mut blake3::Hasher,
}

impl Write for Tee<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.file.write(bytes)?;
        self.hasher.update(&bytes[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .with_context(|| format!("parse {}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("read {}", path.display())),
    }
}

fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<()> {
    let folder = path.parent().expect("a seed file lives in the seed folder");
    fs::create_dir_all(folder).with_context(|| format!("create {}", folder.display()))?;
    let mut staged = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer_pretty(&mut staged, value)?;
    staged.as_file().sync_all()?;
    staged
        .persist(path)
        .map_err(|error| anyhow!("save {}: {}", path.display(), error.error))?;
    Ok(())
}

#[cfg(test)]
#[path = "seeding_tests.rs"]
mod tests;
