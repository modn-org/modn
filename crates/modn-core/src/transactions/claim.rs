//! File claims and the overrides a plan reports for shared managed files.
//!
//! A claim is one package's statement that it writes a destination. Two
//! packages may claim one destination: the higher-priority package wins. The
//! planning layer returns a [`PlanOverride`] for each destination a plan takes
//! from another package instead of refusing the plan.

use crate::error::{coded, ErrorCode};
use crate::planning::InstallPlan;
use crate::state::{RootKind, Store};
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// One managed destination a plan takes from another package.
///
/// The installing package's identifier and digest are unknown while the plan is
/// metadata only, so they stay [`None`] until an install assigns them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct PlanOverride {
    /// Installation root label: `game` or `content`.
    pub root: String,
    /// Game-relative destination the plan writes.
    pub destination: String,
    /// Installing package, once a transaction names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_id: Option<String>,
    /// BLAKE3 digest of the installed bytes, once staging computes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blake3: Option<String>,
    /// Declared bytes of the installed file.
    pub bytes: u64,
    /// Archive entry that supplies the installed file.
    pub archive_entry: String,
    /// Package whose file the plan replaces.
    pub replaced_package: String,
    /// BLAKE3 digest of the file the plan replaces.
    pub replaced_blake3: String,
}

impl PlanOverride {
    pub(super) fn ensure_replaceable(&self, target: &Path) -> Result<u64> {
        let refused = |problem: &str| {
            coded(
                ErrorCode::Conflict,
                format!("CONFLICT: {problem}: {}", target.display()),
            )
        };
        let metadata = match fs::symlink_metadata(target) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(refused("owned file is missing; run 'modn doctor'"));
            }
            metadata => metadata.with_context(|| target.display().to_string())?,
        };
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(refused("owned destination is not a regular file"));
        }
        if super::journal::digest(target)? != self.replaced_blake3 {
            return Err(refused("owned file changed; run 'modn doctor'"));
        }
        Ok(metadata.len())
    }
}

impl InstallPlan {
    /// Refuse the plan when a managed file that it replaces is missing or
    /// changed, as its installation does.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::Conflict`] for the first such file.
    pub fn ensure_replaceable(&self) -> Result<()> {
        for entry in &self.overrides {
            let root = match RootKind::from_label(&entry.root) {
                Some(RootKind::Content) => self.content_root.as_deref(),
                _ => Some(self.game_installation.as_path()),
            };
            let root = root.context("the plan has no content root")?;
            entry.ensure_replaceable(&root.join(&entry.destination))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ClaimedPath<'a> {
    pub(crate) destination: &'a str,
    pub(crate) archive_entry: &'a str,
    pub(crate) bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reservation {
    pub(crate) destination: String,
    pub(crate) package_id: String,
    pub(crate) blake3: String,
}

impl Store {
    pub(crate) fn managed_claim_keys(
        &self,
        game: &Path,
        replaced: Option<&str>,
    ) -> Result<BTreeSet<String>> {
        let mut statement = self.connection.prepare(
            "SELECT file.root, file.relative_path
             FROM managed_files file
             JOIN profile_packages member ON member.package_id = file.package_id
             JOIN profiles profile ON profile.id = member.profile_id
             WHERE file.game_path=?1 AND profile.game_path=?1 AND profile.active=1
               AND file.package_id IS NOT ?2",
        )?;
        let keys = statement
            .query_map(params![game.to_string_lossy().as_ref(), replaced], |row| {
                let root: String = row.get(0)?;
                let destination: String = row.get(1)?;
                Ok(format!(
                    "{root}:{}",
                    crate::transactions::ownership_key(&destination)
                ))
            })?
            .collect::<rusqlite::Result<BTreeSet<_>>>()?;
        Ok(keys)
    }

    pub(crate) fn file_reservations(
        &self,
        game: &Path,
        root: RootKind,
        replaced: Option<&str>,
    ) -> Result<BTreeMap<String, Reservation>> {
        let mut statement = self.connection.prepare(
            "SELECT relative_path, package_id, blake3 FROM managed_files
             WHERE game_path=?1 AND root=?2 AND package_id IS NOT ?3",
        )?;
        let rows = statement
            .query_map(
                params![game.to_string_lossy().as_ref(), root.label(), replaced],
                |row| {
                    let destination: String = row.get(0)?;
                    Ok(Reservation {
                        destination,
                        package_id: row.get(1)?,
                        blake3: row.get(2)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .map(|reservation| {
                (
                    crate::transactions::ownership_key(&reservation.destination),
                    reservation,
                )
            })
            .collect())
    }

    pub(crate) fn shadowing_claim_path(&self, package_id: &str) -> Result<Option<String>> {
        self.connection
            .query_row(
                "SELECT claim.relative_path
                 FROM file_claims claim
                 JOIN managed_files winner
                   ON winner.game_path=claim.game_path
                  AND winner.root=claim.root
                  AND winner.path_key=claim.path_key
                 WHERE winner.package_id=?1 AND claim.package_id<>?1
                 ORDER BY claim.relative_path LIMIT 1",
                [package_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
    }

    pub(crate) fn installed_from(
        &self,
        game: &Path,
        reference: &crate::transactions::CatalogReference,
    ) -> Result<bool> {
        if !self.has_table("catalog_provenance")? {
            return Ok(false);
        }
        Ok(self.connection.query_row(
            "SELECT EXISTS(
                 SELECT 1 FROM managed_packages package
                 JOIN catalog_provenance provenance ON provenance.package_id = package.id
                 WHERE package.game_path=?1 AND provenance.bucket=?2
                   AND provenance.game_id=?3 AND provenance.mod_id=?4)",
            params![
                game.to_string_lossy().as_ref(),
                reference.bucket,
                reference.game_id,
                reference.mod_id
            ],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn installed_archive(&self, game: &Path, archive_blake3: &str) -> Result<bool> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(
                 SELECT 1 FROM managed_packages
                 WHERE game_path=?1 AND archive_blake3=?2)",
            params![game.to_string_lossy().as_ref(), archive_blake3],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn claims_in_active_profile(&self, game: &Path, package_id: &str) -> Result<bool> {
        Ok(self
            .connection
            .query_row(
                "SELECT 1 FROM profile_packages member
                 JOIN profiles profile ON profile.id = member.profile_id
                 WHERE member.package_id=?1 AND profile.game_path=?2 AND profile.active=1",
                params![package_id, game.to_string_lossy().as_ref()],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }
}
