use super::staging::{stage_members, MemberRequest};
use crate::acquisition::ArchiveCache;
use crate::archive::{ArchiveFormat, Inspection};
use crate::error::{code_of, coded, ErrorCode};
use crate::history::{archive_cache_for_state_root, verified_package_archive};
use crate::progress::OperationControl;
use crate::state::Store;
use anyhow::{bail, Result};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

mod hash;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemberCheck {
    Metadata,
    Digest,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Member<'a> {
    pub(crate) package_id: &'a str,
    pub(crate) destination: &'a str,
    pub(crate) archive_entry: &'a str,
    pub(crate) bytes: u64,
    pub(crate) blake3: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MemberProblem {
    MissingArchive,
    NotInstallable(ArchiveFormat),
    MissingEntry,
    SizeMismatch,
    DigestMismatch,
    Unreadable(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MemberStatus {
    Verified { digest: Option<String> },
    Unavailable(MemberProblem),
}

impl MemberProblem {
    pub(crate) fn reason(&self) -> String {
        match self {
            Self::MissingArchive => "missing archive".into(),
            Self::NotInstallable(_) => "archive format cannot be installed".into(),
            Self::MissingEntry => "archive entry is missing".into(),
            Self::SizeMismatch | Self::DigestMismatch => "archive entry changed".into(),
            Self::Unreadable(reason) => reason.clone(),
        }
    }

    pub(crate) fn health_detail(&self, entry: &str) -> String {
        match self {
            Self::MissingArchive => {
                "the verified archive cache holds no archive with this package's recorded digest"
                    .into()
            }
            _ => format!("the verified archive has no entry {entry:?} with the recorded size"),
        }
    }
}

pub(crate) struct VerifiedMembers<'a> {
    store: &'a Store,
    cache: ArchiveCache,
    packages: HashMap<String, Option<PathBuf>>,
    inspections: HashMap<PathBuf, Result<Inspection, String>>,
}

impl<'a> VerifiedMembers<'a> {
    pub(crate) fn new(store: &'a Store) -> Self {
        Self::with_cache(store, cache(store))
    }

    pub(crate) fn with_cache(store: &'a Store, cache: ArchiveCache) -> Self {
        Self {
            store,
            cache,
            packages: HashMap::new(),
            inspections: HashMap::new(),
        }
    }

    pub(crate) fn archive(&mut self, package_id: &str) -> Result<Option<PathBuf>> {
        if let Some(archive) = self.packages.get(package_id) {
            return Ok(archive.clone());
        }
        let archive = verified_package_archive(self.store, &self.cache, package_id)?;
        self.packages.insert(package_id.to_owned(), archive.clone());
        Ok(archive)
    }

    pub(crate) fn check(
        &mut self,
        member: Member<'_>,
        check: MemberCheck,
        control: &OperationControl,
    ) -> Result<MemberStatus> {
        let Some(archive) = self.archive(member.package_id)? else {
            return Ok(MemberStatus::Unavailable(MemberProblem::MissingArchive));
        };
        let inspection = match self.inspection(&archive) {
            Ok(inspection) => inspection,
            Err(error) => {
                return Ok(MemberStatus::Unavailable(MemberProblem::Unreadable(
                    error.clone(),
                )))
            }
        };
        if !inspection.format.is_installable() {
            return Ok(MemberStatus::Unavailable(MemberProblem::NotInstallable(
                inspection.format,
            )));
        }
        if let Some(problem) = entry_problem(inspection, member.archive_entry, member.bytes) {
            return Ok(MemberStatus::Unavailable(problem));
        }
        if check == MemberCheck::Metadata {
            return Ok(MemberStatus::Verified { digest: None });
        }
        let digests = match hash::hash_members(
            &archive,
            inspection,
            &[(member.archive_entry, member.bytes)],
            control,
        ) {
            Ok(digests) => digests,
            Err(error) if code_of(&error) == Some(ErrorCode::Cancelled) => return Err(error),
            Err(error) => {
                return Ok(MemberStatus::Unavailable(MemberProblem::Unreadable(
                    format!("{error:#}"),
                )))
            }
        };
        let digest = digests
            .into_iter()
            .next()
            .expect("one request produces one digest");
        if digest != member.blake3 {
            return Ok(MemberStatus::Unavailable(MemberProblem::DigestMismatch));
        }
        Ok(MemberStatus::Verified {
            digest: Some(digest),
        })
    }

    pub(crate) fn stage_member(
        &mut self,
        member: Member<'_>,
        staging: &Path,
        ordinal: usize,
        control: &OperationControl,
    ) -> Result<PathBuf> {
        let Some(archive) = self.archive(member.package_id)? else {
            return Err(missing_archive_error(member.package_id, member.destination));
        };
        let inspection = match self.inspection(&archive) {
            Ok(inspection) => inspection,
            Err(error) => {
                return Err(missing_member_error(
                    &member,
                    MemberProblem::Unreadable(error.clone()),
                ))
            }
        };
        stage_with_inspection(&archive, inspection, &member, staging, ordinal, control)
    }

    fn inspection(&mut self, archive: &Path) -> &Result<Inspection, String> {
        if !self.inspections.contains_key(archive) {
            let inspected = crate::archive::inspect(archive).map_err(|error| format!("{error:#}"));
            self.inspections.insert(archive.to_path_buf(), inspected);
        }
        self.inspections
            .get(archive)
            .expect("the archive was just inspected")
    }
}

pub(crate) fn cache(store: &Store) -> ArchiveCache {
    archive_cache_for_state_root(&store.state_root)
}

pub(crate) fn stage_member(
    archive: &Path,
    member: Member<'_>,
    staging: &Path,
    ordinal: usize,
    control: &OperationControl,
) -> Result<PathBuf> {
    let inspection = crate::archive::inspect(archive)?;
    stage_with_inspection(archive, &inspection, &member, staging, ordinal, control)
}

fn stage_with_inspection(
    archive: &Path,
    inspection: &Inspection,
    member: &Member<'_>,
    staging: &Path,
    ordinal: usize,
    control: &OperationControl,
) -> Result<PathBuf> {
    if !inspection.format.is_installable() {
        return Err(missing_member_error(
            member,
            MemberProblem::NotInstallable(inspection.format),
        ));
    }
    if let Some(problem) = entry_problem(inspection, member.archive_entry, member.bytes) {
        return Err(missing_member_error(member, problem));
    }
    let request = MemberRequest {
        ordinal,
        source: member.archive_entry,
        bytes: member.bytes,
    };
    let staged =
        stage_members(archive, inspection, &[request], staging, control).map_err(|error| {
            if code_of(&error) == Some(ErrorCode::Cancelled) {
                error
            } else {
                missing_member_error(member, MemberProblem::Unreadable(format!("{error:#}")))
            }
        })?;
    let staged = staged
        .into_iter()
        .next()
        .ok_or_else(|| missing_member_error(member, MemberProblem::MissingEntry))?;
    if staged.bytes != member.bytes || staged.blake3 != member.blake3 {
        return Err(missing_member_error(member, MemberProblem::DigestMismatch));
    }
    Ok(staged.path)
}

pub(crate) fn member_digests(
    archive: &Path,
    requests: &[(&str, u64)],
    control: &OperationControl,
) -> Result<Vec<String>> {
    control.checkpoint()?;
    let inspection = crate::archive::inspect(archive)?;
    if !inspection.format.is_installable() {
        bail!("archive format cannot be installed");
    }
    for &(entry, bytes) in requests {
        if let Some(problem) = entry_problem(&inspection, entry, bytes) {
            bail!("{}", problem.reason());
        }
    }
    hash::hash_members(archive, &inspection, requests, control)
}

pub(crate) fn missing_archive_error(package_id: &str, destination: &str) -> anyhow::Error {
    coded(
        ErrorCode::ProfileArchiveMissing,
        format!(
            "PROFILE_ARCHIVE_MISSING: package {package_id} has no verified archive in the cache to restore {destination}; run 'modn cache show' or reacquire the package"
        ),
    )
}

pub(crate) fn missing_member_error(member: &Member<'_>, problem: MemberProblem) -> anyhow::Error {
    coded(
        ErrorCode::ProfileArchiveMissing,
        format!(
            "PROFILE_ARCHIVE_MISSING: package {} cannot restore {} from archive entry {}: {}; run 'modn cache show' or reacquire the package",
            member.package_id,
            member.destination,
            member.archive_entry,
            problem.reason()
        ),
    )
}

pub(crate) fn missing_switch_error(missing: &BTreeMap<String, Vec<String>>) -> anyhow::Error {
    let lines: Vec<String> = missing
        .iter()
        .map(|(package, paths)| {
            let first = paths.first().map_or("", String::as_str);
            let more = match paths.len() {
                0 | 1 => String::new(),
                count => format!(" and {} more path(s)", count - 1),
            };
            format!(
                "PROFILE_ARCHIVE_MISSING: package {package} has no verified archive member for {first}{more}; run 'modn cache show' or reacquire the package"
            )
        })
        .collect();
    coded(ErrorCode::ProfileArchiveMissing, lines.join("\n"))
}

fn entry_problem(
    inspection: &Inspection,
    archive_entry: &str,
    bytes: u64,
) -> Option<MemberProblem> {
    let Some(entry) = inspection
        .files
        .iter()
        .find(|entry| entry.entry == archive_entry)
    else {
        return Some(MemberProblem::MissingEntry);
    };
    if entry.bytes != bytes {
        return Some(MemberProblem::SizeMismatch);
    }
    None
}
