use super::lock::{acquire_lock, LOCK_WAIT};
use super::manifest::valid_id;
use super::store::{bounded_json, BucketStore, Registration};
use anyhow::{bail, Result};
use serde::Serialize;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const RETIRED_CATALOGS: &str = ".retired-catalogs";

pub(super) const RETIRED_GRACE: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Debug, Serialize)]
struct RetiredCatalog {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    bucket: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retired_at: Option<u64>,
}

impl BucketStore {
    pub(super) fn retire_catalog_snapshot(&self, bucket: &str, path: &Path) {
        let Some(name) = Self::snapshot_name(&self.root, path) else {
            return;
        };
        let mut retired = self.retired_catalogs();
        if let Some(entry) = retired.iter_mut().find(|entry| entry.name == name) {
            let mut changed = false;
            if entry.bucket.is_none() {
                entry.bucket = Some(bucket.to_owned());
                changed = true;
            }
            if entry.retired_at.is_none() {
                entry.retired_at = Some(self.retired_now());
                changed = true;
            }
            if changed {
                let _ = self.write_retired_catalogs(&retired);
            }
            return;
        }
        retired.push(RetiredCatalog {
            name,
            bucket: Some(bucket.to_owned()),
            retired_at: Some(self.retired_now()),
        });
        let _ = self.write_retired_catalogs(&retired);
    }

    pub(super) fn purge_retired_catalog_snapshots(&self) {
        let mut retired = self.retired_catalogs();
        if retired.is_empty() {
            return;
        }
        let Ok(registrations) = self.registrations() else {
            return;
        };
        let now = self.retired_now();
        let mut changed = false;
        retired.retain_mut(|entry| {
            let Some(snapshot) = self.catalog_snapshot_path(&entry.name) else {
                changed = true;
                return false;
            };
            if !snapshot.is_dir() {
                changed = true;
                return false;
            }
            if registrations
                .values()
                .any(|registration| registration.path.starts_with(&snapshot))
            {
                return true;
            }
            let Some(retired_at) = entry.retired_at else {
                entry.retired_at = Some(now);
                changed = true;
                return true;
            };
            if now.saturating_sub(retired_at) < RETIRED_GRACE.as_secs() {
                return true;
            }
            if fs::remove_dir_all(&snapshot).is_err() {
                return true;
            }
            changed = true;
            false
        });
        if retired.is_empty() {
            let _ = fs::remove_file(self.root.join(RETIRED_CATALOGS));
        } else if changed {
            let _ = self.write_retired_catalogs(&retired);
        }
    }

    /// Forget a registered bucket without touching its source or game files.
    ///
    /// A catalog tree that this store created for the bucket is removed after
    /// the registration file is gone, together with the trees this bucket
    /// retired. A local folder source and a tree that another registration
    /// still names are never removed.
    pub fn remove(&self, name: &str) -> Result<()> {
        if !valid_id(name) || name == "main" {
            bail!("cannot remove the reserved main bucket");
        }
        Self::check_registry_root(&self.root)?;
        if !self.root.exists() {
            bail!("bucket is not registered: {name}");
        }
        let _lock = acquire_lock(
            &self.root.join(".git-sync.lock"),
            "unsafe bucket lock",
            "bucket sync already running",
            LOCK_WAIT,
        )?;
        if !self.registrations()?.contains_key(name) {
            if self.has_followed_file(name)? {
                return self.forget_followed_catalog_locked(name);
            }
            bail!("bucket is not registered: {name}");
        }
        let registration = self.registration(name)?;
        let reg_dir = self.root.join("registrations");
        let reg_path = reg_dir.join(format!("{name}.json"));
        let saved_registration = fs::read(&reg_path)?;
        self.remove_registration_file(name)?;
        if let Err(error) = self.forget_followed_catalog_locked(name) {
            if let Err(restore_error) = restore_file(&reg_dir, &reg_path, &saved_registration) {
                return Err(error.context(format!(
                    "failed to restore registration for {name}: {restore_error}"
                )));
            }
            return Err(error);
        }
        self.remove_bucket_catalog_trees(name, &registration);
        Ok(())
    }

    fn remove_registration_file(&self, name: &str) -> Result<()> {
        #[cfg(test)]
        if self
            .fail_next_registration_remove
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            bail!("injected registration removal failure");
        }
        fs::remove_file(self.root.join("registrations").join(format!("{name}.json")))?;
        Ok(())
    }

    fn remove_bucket_catalog_trees(&self, name: &str, registration: &Registration) {
        let Ok(registrations) = self.registrations() else {
            return;
        };
        let referenced = |snapshot: &Path| {
            registrations
                .values()
                .any(|registration| registration.path.starts_with(snapshot))
        };
        if registration.is_catalog() {
            if let Some(snapshot) = Self::snapshot_path(&self.root, &registration.path) {
                if !referenced(&snapshot) {
                    let _ = fs::remove_dir_all(&snapshot);
                }
            }
        }
        let mut retired = self.retired_catalogs();
        let before = retired.len();
        retired.retain(|entry| {
            if entry.bucket.as_deref() != Some(name) {
                return true;
            }
            let Some(snapshot) = self.catalog_snapshot_path(&entry.name) else {
                return false;
            };
            if referenced(&snapshot) {
                return true;
            }
            let _ = fs::remove_dir_all(&snapshot);
            snapshot.exists()
        });
        if retired.is_empty() {
            let _ = fs::remove_file(self.root.join(RETIRED_CATALOGS));
        } else if retired.len() != before {
            let _ = self.write_retired_catalogs(&retired);
        }
    }

    pub(super) fn clock_seconds(&self) -> u64 {
        self.retired_now()
    }

    fn retired_now(&self) -> u64 {
        #[cfg(test)]
        if let Some(clock) = &self.clock {
            return clock();
        }
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since_epoch| since_epoch.as_secs())
    }

    fn retired_catalogs(&self) -> Vec<RetiredCatalog> {
        let path = self.root.join(RETIRED_CATALOGS);
        if !path.is_file() {
            return Vec::new();
        }
        let Ok(values) = bounded_json::<Vec<serde_json::Value>>(&path) else {
            return Vec::new();
        };
        values
            .into_iter()
            .filter_map(parse_retired_catalog)
            .collect()
    }

    fn write_retired_catalogs(&self, retired: &[RetiredCatalog]) -> Result<()> {
        let mut temp = tempfile::NamedTempFile::new_in(&self.root)?;
        serde_json::to_writer(&mut temp, retired)?;
        temp.as_file().sync_all()?;
        temp.persist(self.root.join(RETIRED_CATALOGS))?;
        Ok(())
    }

    fn catalog_snapshot_path(&self, name: &str) -> Option<PathBuf> {
        let mut components = Path::new(name).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(_)), None) => Some(self.root.join(name)),
            _ => None,
        }
    }

    fn snapshot_name(root: &Path, path: &Path) -> Option<String> {
        let snapshot = path
            .ancestors()
            .find(|candidate| candidate.parent() == Some(root))?;
        Some(snapshot.file_name()?.to_string_lossy().into_owned())
    }

    fn snapshot_path(root: &Path, path: &Path) -> Option<PathBuf> {
        Self::snapshot_name(root, path).map(|name| root.join(name))
    }
}

fn restore_file(dir: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write as _;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

fn parse_retired_catalog(value: serde_json::Value) -> Option<RetiredCatalog> {
    if let Some(name) = value.as_str() {
        return Some(RetiredCatalog {
            name: name.to_owned(),
            bucket: None,
            retired_at: None,
        });
    }
    let object = value.as_object()?;
    let name = object.get("name")?.as_str()?.to_owned();
    let bucket = object
        .get("bucket")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let retired_at = object.get("retired_at").and_then(serde_json::Value::as_u64);
    Some(RetiredCatalog {
        name,
        bucket,
        retired_at,
    })
}
