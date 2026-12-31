//! Read-only health of the active profile and of the archives a restore needs.
//!
//! The active profile decides the files on disk. Its enabled packages claim
//! paths, and the enabled package with the highest priority wins each path.
//! This module compares the stored winner of every claimed path with the
//! priority winner, and checks that the verified archive cache still holds the
//! bytes needed to restore a shadowed claim or to switch to another profile.
//!
//! Every lookup is a read. Doctor never repairs, never writes game files and
//! never changes the archive cache.

use crate::profile_priority;
use crate::progress::OperationControl;
use crate::state::Store;
use crate::transactions::verified_members::{Member, MemberCheck, MemberStatus, VerifiedMembers};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::fmt;
use std::path::Path;

/// Health of one installation's active profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ProfileHealth {
    /// User-facing name of the active profile.
    pub name: String,
    /// Whether the profile decides the files on disk. Always true for the
    /// active profile this report describes.
    pub active: bool,
    /// Memberships in the profile, enabled and disabled.
    pub packages: usize,
    /// Paths that at least two enabled members claim.
    pub overlapping_files: usize,
    /// True when no issue was found.
    pub consistent: bool,
    /// Issues ordered by kind, then path, then package.
    pub issues: Vec<ProfileIssue>,
}

/// One profile health issue.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[non_exhaustive]
pub struct ProfileIssue {
    /// What is wrong.
    pub kind: IssueKind,
    /// Root-relative path, prefixed with its root label when that is not
    /// `game`. Empty when the issue is not about a file.
    pub path: String,
    /// Package the issue is about.
    pub package: String,
    /// Observed state, in one sentence.
    pub detail: String,
    /// Safe command that resolves the issue.
    pub advice: String,
}

/// The kind of a profile health issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum IssueKind {
    /// The stored winner of a path is not the priority winner.
    WinnerMismatch,
    /// A shadowed claim cannot be restored: its verified archive is missing or
    /// its bytes changed.
    ShadowedClaimUnrecoverable,
    /// A package that a profile switch would write has no verified archive.
    OtherProfileArchiveMissing,
    /// An enabled package needs a package that the active profile does not use.
    RequiredPackageOff,
}

impl IssueKind {
    /// Stable label used in text and JSON output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::WinnerMismatch => "winner_mismatch",
            Self::ShadowedClaimUnrecoverable => "shadowed_claim_unrecoverable",
            Self::OtherProfileArchiveMissing => "other_profile_archive_missing",
            Self::RequiredPackageOff => "required_package_off",
        }
    }

    /// Safe command that resolves an issue of this kind.
    #[must_use]
    pub const fn advice(self) -> &'static str {
        match self {
            Self::WinnerMismatch => "modn profile apply --yes",
            Self::ShadowedClaimUnrecoverable | Self::OtherProfileArchiveMissing => {
                "modn cache show"
            }
            Self::RequiredPackageOff => "modn profile enable <package> --yes",
        }
    }
}

impl fmt::Display for IssueKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Read the health of the active profile of `game`, or `None` when the
/// installation has no active profile.
///
/// # Errors
///
/// Returns a state read error when the database cannot be queried.
pub fn health(store: &Store, game: &Path) -> Result<Option<ProfileHealth>> {
    let game_text = game.to_string_lossy();
    let Some((profile_id, name)) = active_profile(&store.connection, &game_text)? else {
        return Ok(None);
    };
    let packages = member_count(&store.connection, &profile_id)?;
    let groups = groups(&store.connection, &game_text, &profile_id)?;
    let stored = stored_winners(&store.connection, &game_text)?;
    let mut members = VerifiedMembers::new(store);
    let mut issues = Vec::new();
    for group in &groups {
        let winner = &group[0];
        match stored.get(&(winner.root.clone(), winner.path_key.clone())) {
            Some(stored) if stored == &winner.package => {}
            Some(stored) => issues.push(issue(
                IssueKind::WinnerMismatch,
                winner,
                format!("the stored winner is {stored}"),
            )),
            None => issues.push(issue(
                IssueKind::WinnerMismatch,
                winner,
                "no managed file records a winner for the claimed path".into(),
            )),
        }
        for shadowed in &group[1..] {
            if let Some(detail) = problem(&mut members, shadowed)? {
                issues.push(issue(
                    IssueKind::ShadowedClaimUnrecoverable,
                    shadowed,
                    detail,
                ));
            }
        }
    }
    issues.extend(other_profile_issues(store, &game_text, &mut members)?);
    issues.extend(required_package_issues(store, &profile_id)?);
    issues.sort();
    Ok(Some(ProfileHealth {
        name,
        active: true,
        packages,
        overlapping_files: groups.iter().filter(|group| group.len() > 1).count(),
        consistent: issues.is_empty(),
        issues,
    }))
}

fn issue(kind: IssueKind, claim: &Claim, detail: String) -> ProfileIssue {
    ProfileIssue {
        kind,
        path: claim.display_path(),
        package: claim.package.clone(),
        detail,
        advice: kind.advice().into(),
    }
}

#[derive(Clone)]
struct Claim {
    root: String,
    path_key: String,
    relative_path: String,
    package: String,
    archive_entry: String,
    blake3: String,
    bytes: u64,
}

impl Claim {
    fn display_path(&self) -> String {
        if self.root == "game" {
            self.relative_path.clone()
        } else {
            format!("{}/{}", self.root, self.relative_path)
        }
    }
}

fn active_profile(connection: &Connection, game: &str) -> Result<Option<(String, String)>> {
    Ok(connection
        .query_row(
            "SELECT id, name FROM profiles WHERE game_path=?1 AND active=1",
            [game],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

fn member_count(connection: &Connection, profile_id: &str) -> Result<usize> {
    let count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM profile_packages WHERE profile_id=?1",
        [profile_id],
        |row| row.get(0),
    )?;
    Ok(count.max(0) as usize)
}

fn groups(connection: &Connection, game: &str, profile_id: &str) -> Result<Vec<Vec<Claim>>> {
    Ok(
        profile_priority::profile_paths(connection, game, profile_id)?
            .into_iter()
            .map(|path| {
                path.claims
                    .into_iter()
                    .map(|claim| Claim {
                        root: claim.root,
                        path_key: claim.path_key,
                        relative_path: claim.relative_path,
                        package: claim.package_id,
                        archive_entry: claim.archive_entry,
                        blake3: claim.blake3,
                        bytes: claim.bytes,
                    })
                    .collect()
            })
            .collect(),
    )
}

fn stored_winners(
    connection: &Connection,
    game: &str,
) -> Result<HashMap<(String, String), String>> {
    let mut statement = connection
        .prepare("SELECT root, path_key, package_id FROM managed_files WHERE game_path=?1")?;
    let rows = statement
        .query_map([game], |row| {
            Ok((
                (row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().collect())
}

fn other_profile_issues(
    store: &Store,
    game: &str,
    members: &mut VerifiedMembers<'_>,
) -> Result<Vec<ProfileIssue>> {
    let mut statement = store.connection.prepare(
        "SELECT id, name FROM profiles WHERE game_path=?1 AND active=0 ORDER BY name, id",
    )?;
    let profiles = statement
        .query_map([game], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut issues = Vec::new();
    for (profile_id, name) in profiles {
        for group in groups(&store.connection, game, &profile_id)? {
            let winner = &group[0];
            if let Some(detail) = problem(members, winner)? {
                issues.push(issue(
                    IssueKind::OtherProfileArchiveMissing,
                    winner,
                    format!("profile {name:?} would need this file: {detail}"),
                ));
            }
        }
    }
    Ok(issues)
}

fn required_package_issues(store: &Store, profile_id: &str) -> Result<Vec<ProfileIssue>> {
    if !store.has_table("package_dependencies")? {
        return Ok(Vec::new());
    }
    let mut statement = store.connection.prepare(
        "SELECT dependency.dependency_id, dependency.package_id
         FROM package_dependencies dependency
         JOIN profile_packages member ON member.package_id = dependency.package_id
              AND member.profile_id = ?1 AND member.enabled = 1
         WHERE NOT EXISTS (
             SELECT 1 FROM profile_packages required
             WHERE required.profile_id = ?1 AND required.enabled = 1
               AND required.package_id = dependency.dependency_id)",
    )?;
    let issues = statement
        .query_map([profile_id], |row| {
            let needed_by: String = row.get(1)?;
            Ok(ProfileIssue {
                kind: IssueKind::RequiredPackageOff,
                path: String::new(),
                package: row.get(0)?,
                detail: format!("package {needed_by} needs this package"),
                advice: IssueKind::RequiredPackageOff.advice().into(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(issues)
}

fn problem(members: &mut VerifiedMembers<'_>, claim: &Claim) -> Result<Option<String>> {
    let member = Member {
        package_id: &claim.package,
        destination: &claim.relative_path,
        archive_entry: &claim.archive_entry,
        bytes: claim.bytes,
        blake3: &claim.blake3,
    };
    let control = OperationControl::default();
    match members.check(member, MemberCheck::Metadata, &control)? {
        MemberStatus::Verified { .. } => Ok(None),
        MemberStatus::Unavailable(problem) => Ok(Some(problem.health_detail(&claim.archive_entry))),
    }
}
