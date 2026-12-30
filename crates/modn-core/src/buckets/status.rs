use super::sequence::read_sequence;
use super::store::{bounded_json, Registration};
use super::trust::ModuleTrustState;
use super::trust_decision::ModuleSourceRegistrationFacts;
use super::{BucketInfo, BucketStore};
use crate::bucket_digest;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

const MAIN_STATUS_FILE: &str = "main-status.json";

/// Status summary for the profile's official `main` bucket copy.
#[expect(
    missing_docs,
    reason = "Public status record fields are self-describing"
)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct MainBucketStatus {
    pub present: bool,
    pub name: String,
    pub title: Option<String>,
    pub release: Option<String>,
    pub digest: Option<String>,
    pub sequence: Option<u64>,
    pub updated_at: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredMainStatus {
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    updated_at: Option<String>,
}

impl BucketStore {
    /// Inspect the local `main` bucket without failing when it has not been downloaded yet.
    pub fn main_status(&self) -> Result<MainBucketStatus> {
        let root = self.roots.official_bucket_root();
        Self::check_registry_root(&root)?;
        let main = self.roots.official_main();
        match fs::symlink_metadata(&main) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(MainBucketStatus {
                    present: false,
                    name: "main".into(),
                    title: None,
                    release: None,
                    digest: None,
                    sequence: None,
                    updated_at: None,
                });
            }
            Err(error) => return Err(error.into()),
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                bail!("unsafe official main bucket directory: {}", main.display());
            }
            Ok(_) => {}
        }
        let info = self.load_info("main", &main, ModuleTrustState::Main)?;
        let digest = bucket_digest::directory_digest(&main)?;
        let sequence = read_sequence(&main)?.map(|seq| seq.sequence());
        let stored = self.read_stored_main_status()?;
        let release = stored.as_ref().and_then(|record| record.release.clone());
        let updated_at = stored
            .and_then(|record| record.updated_at)
            .or_else(|| file_modified_utc(&main.join("bucket.json")));
        Ok(MainBucketStatus {
            present: true,
            name: info.name,
            title: Some(info.title),
            release,
            digest: Some(digest),
            sequence,
            updated_at,
        })
    }

    /// Record the accepted release tag and UTC update timestamp beside the local `main` bucket.
    pub fn record_main_status(&self, release: Option<&str>) -> Result<()> {
        let root = self.roots.official_bucket_root();
        Self::check_registry_root(&root)?;
        fs::create_dir_all(&root)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| format_utc_seconds(duration.as_secs()))
            .ok();
        let record = StoredMainStatus {
            schema_version: 1,
            release: release.map(str::to_owned),
            updated_at: now,
        };
        let bytes = serde_json::to_vec(&record)?;
        let mut temp = tempfile::NamedTempFile::new_in(&root)?;
        temp.as_file_mut().write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(root.join(MAIN_STATUS_FILE))?;
        Ok(())
    }

    /// List registered community and local buckets without requiring `main` to exist.
    pub fn list_registered(&self) -> Result<Vec<BucketInfo>> {
        self.registered()?
            .into_iter()
            .map(|(_, info)| info)
            .collect()
    }

    /// Read each registered community and local bucket by its name.
    ///
    /// # Errors
    ///
    /// Returns an error when the registrations cannot be read. A bucket that
    /// cannot be read has its own error in the list.
    pub fn registered(&self) -> Result<Vec<(String, Result<BucketInfo>)>> {
        Ok(self
            .registrations()?
            .into_iter()
            .map(|(id, registration)| {
                let info = self.registered_info(&id, &registration);
                (id, info)
            })
            .collect())
    }

    fn registered_info(&self, id: &str, registration: &Registration) -> Result<BucketInfo> {
        let revision = registration.revision(id)?;
        let trust =
            ModuleSourceRegistrationFacts::from_registration(registration).bucket_trust_state();
        let signer_key_id = revision.map(|revision| revision.signer().key_id.clone());
        let signer = registration.catalog_signer();
        let revocation_key_id = signer.and_then(|signer| signer.revocation_key_id.clone());
        let previous_signers = signer
            .map(|signer| signer.previous_signers.clone())
            .unwrap_or_default();
        let revoked_signers = signer
            .map(|signer| signer.revoked_signers.clone())
            .unwrap_or_default();
        let primary = super::mirrors::registration_primary(registration);
        let source_kind = primary.as_ref().map(|host| host.kind_name().to_owned());
        let mut info = self.load_info(id, &registration.path, trust)?;
        info.signer_key_id = signer_key_id;
        info.revocation_key_id = revocation_key_id;
        info.previous_signers = previous_signers;
        info.revoked_signers = revoked_signers;
        info.source_kind = source_kind;
        info.primary = primary;
        info.mirrors = super::mirrors::registration_mirrors(registration);
        if let Some(followed) = self.followed_catalog(id)? {
            info.followed_key = Some(followed.key.key_id().to_string());
            info.origin_source = Some(followed.origin_source);
        }
        Ok(info)
    }

    fn read_stored_main_status(&self) -> Result<Option<StoredMainStatus>> {
        let path = self.roots.official_bucket_root().join(MAIN_STATUS_FILE);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        let record: StoredMainStatus = bounded_json(&path)?;
        if record.schema_version != 1 {
            return Ok(None);
        }
        Ok(Some(record))
    }
}

fn file_modified_utc(path: &std::path::Path) -> Option<String> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let seconds = modified.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(format_utc_seconds(seconds))
}

fn format_utc_seconds(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let rem = seconds % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).unwrap_or(0) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::{format_utc_seconds, BucketStore};
    use crate::manager_roots::ManagerRoots;
    use std::fs;

    #[test]
    fn missing_main_bucket_reports_absent_without_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = BucketStore::new(&ManagerRoots::new(dir.path(), None));
        let status = store.main_status().expect("status");
        assert!(!status.present);
        assert_eq!(status.name, "main");
        assert!(status.title.is_none());
        assert!(status.release.is_none());
        assert!(status.digest.is_none());
        assert!(status.updated_at.is_none());
    }

    #[test]
    fn present_main_bucket_reports_digest_and_recorded_release_timestamp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let main = dir.path().join("buckets").join("main");
        fs::create_dir_all(&main).expect("main dir");
        fs::write(
            main.join("bucket.json"),
            br#"{"schema_version":2,"name":"main","title":"Official"}"#,
        )
        .expect("bucket.json");
        let store = BucketStore::new(&ManagerRoots::new(dir.path(), None));
        let fallback = store.main_status().expect("status before record");
        assert!(fallback.present);
        assert_eq!(fallback.title.as_deref(), Some("Official"));
        assert!(fallback.digest.as_deref().is_some_and(|d| d.len() == 64));
        assert!(fallback.release.is_none());
        assert!(fallback.updated_at.is_some());

        store
            .record_main_status(Some("v2026.12.16"))
            .expect("record status");
        let recorded = store.main_status().expect("status after record");
        assert_eq!(recorded.release.as_deref(), Some("v2026.12.16"));
        assert!(recorded
            .updated_at
            .as_deref()
            .is_some_and(|ts| ts.ends_with('Z') && ts.len() == 20));
    }

    #[test]
    fn utc_formatter_matches_known_epoch_and_leap_dates() {
        assert_eq!(format_utc_seconds(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc_seconds(1_709_164_800), "2024-02-29T00:00:00Z");
    }
}
