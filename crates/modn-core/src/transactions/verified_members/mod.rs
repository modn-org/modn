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
    inspections: HashMap<PathBuf, Result<Inspected, String>>,
}

struct Inspected {
    inspection: Inspection,
    sizes: HashMap<String, u64>,
}

impl Inspected {
    fn open(archive: &Path) -> Result<Self> {
        let inspection = crate::archive::inspect(archive)?;
        let sizes = inspection
            .files
            .iter()
            .map(|entry| (entry.entry.clone(), entry.bytes))
            .collect();
        Ok(Self { inspection, sizes })
    }

    fn problem(&self, archive_entry: &str, bytes: u64) -> Option<MemberProblem> {
        if !self.inspection.format.is_installable() {
            return Some(MemberProblem::NotInstallable(self.inspection.format));
        }
        match self.sizes.get(archive_entry) {
            None => Some(MemberProblem::MissingEntry),
            Some(&found) if found != bytes => Some(MemberProblem::SizeMismatch),
            Some(_) => None,
        }
    }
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

    pub(crate) fn with_archives(
        store: &'a Store,
        archives: impl IntoIterator<Item = (String, PathBuf)>,
    ) -> Self {
        let mut members = Self::new(store);
        members.packages = archives
            .into_iter()
            .map(|(package, archive)| (package, Some(archive)))
            .collect();
        members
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
        let mut statuses = self.check_all(&[member], check, control)?;
        Ok(statuses.remove(0))
    }

    pub(crate) fn check_all(
        &mut self,
        members: &[Member<'_>],
        check: MemberCheck,
        control: &OperationControl,
    ) -> Result<Vec<MemberStatus>> {
        let mut statuses = vec![MemberStatus::Verified { digest: None }; members.len()];
        for batch in batches(members) {
            let problem = match self.archive(members[batch[0]].package_id)? {
                None => MemberProblem::MissingArchive,
                Some(archive) => match self.inspected(&archive) {
                    Err(error) => MemberProblem::Unreadable(error.clone()),
                    Ok(inspected) => {
                        check_batch(
                            &archive,
                            inspected,
                            members,
                            &batch,
                            check,
                            control,
                            &mut statuses,
                        )?;
                        continue;
                    }
                },
            };
            for index in batch {
                statuses[index] = MemberStatus::Unavailable(problem.clone());
            }
        }
        Ok(statuses)
    }

    pub(crate) fn stage_all(
        &mut self,
        members: &[Member<'_>],
        ordinals: &[usize],
        staging: &Path,
        control: &OperationControl,
    ) -> Result<Vec<PathBuf>> {
        let mut paths = vec![PathBuf::new(); members.len()];
        for batch in batches(members) {
            let first = &members[batch[0]];
            let Some(archive) = self.archive(first.package_id)? else {
                return Err(missing_archive_error(first.package_id, first.destination));
            };
            let inspected = match self.inspected(&archive) {
                Ok(inspected) => inspected,
                Err(error) => {
                    return Err(missing_member_error(
                        first,
                        MemberProblem::Unreadable(error.clone()),
                    ))
                }
            };
            for &index in &batch {
                let member = &members[index];
                if let Some(problem) = inspected.problem(member.archive_entry, member.bytes) {
                    return Err(missing_member_error(member, problem));
                }
            }
            let requests: Vec<MemberRequest<'_>> = batch
                .iter()
                .map(|&index| MemberRequest {
                    ordinal: ordinals[index],
                    source: members[index].archive_entry,
                    bytes: members[index].bytes,
                })
                .collect();
            #[cfg(test)]
            count_archive_read();
            let staged =
                stage_members(&archive, &inspected.inspection, &requests, staging, control)
                    .map_err(|error| {
                        if code_of(&error) == Some(ErrorCode::Cancelled) {
                            error
                        } else {
                            missing_member_error(
                                first,
                                MemberProblem::Unreadable(format!("{error:#}")),
                            )
                        }
                    })?;
            for (&index, staged) in batch.iter().zip(staged) {
                let member = &members[index];
                if staged.bytes != member.bytes || staged.blake3 != member.blake3 {
                    return Err(missing_member_error(member, MemberProblem::DigestMismatch));
                }
                paths[index] = staged.path;
            }
        }
        Ok(paths)
    }

    fn inspected(&mut self, archive: &Path) -> &Result<Inspected, String> {
        self.inspections
            .entry(archive.to_path_buf())
            .or_insert_with(|| Inspected::open(archive).map_err(|error| format!("{error:#}")))
    }
}

// A 7z decoder yields each entry once, so a second member with the same entry
// goes into another batch.
fn batches(members: &[Member<'_>]) -> Vec<Vec<usize>> {
    let mut seen: HashMap<(&str, &str), usize> = HashMap::new();
    let mut batches: BTreeMap<(&str, usize), Vec<usize>> = BTreeMap::new();
    for (index, member) in members.iter().enumerate() {
        let round = seen
            .entry((member.package_id, member.archive_entry))
            .or_default();
        batches
            .entry((member.package_id, *round))
            .or_default()
            .push(index);
        *round += 1;
    }
    batches.into_values().collect()
}

fn check_batch(
    archive: &Path,
    inspected: &Inspected,
    members: &[Member<'_>],
    batch: &[usize],
    check: MemberCheck,
    control: &OperationControl,
    statuses: &mut [MemberStatus],
) -> Result<()> {
    let mut readable = Vec::with_capacity(batch.len());
    for &index in batch {
        let member = &members[index];
        match inspected.problem(member.archive_entry, member.bytes) {
            Some(problem) => statuses[index] = MemberStatus::Unavailable(problem),
            None => readable.push(index),
        }
    }
    if check == MemberCheck::Metadata || readable.is_empty() {
        return Ok(());
    }
    let requests: Vec<(&str, u64)> = readable
        .iter()
        .map(|&index| (members[index].archive_entry, members[index].bytes))
        .collect();
    #[cfg(test)]
    count_archive_read();
    match hash::hash_members(archive, &inspected.inspection, &requests, control) {
        Ok(digests) => {
            for (index, digest) in readable.into_iter().zip(digests) {
                statuses[index] = if digest == members[index].blake3 {
                    MemberStatus::Verified {
                        digest: Some(digest),
                    }
                } else {
                    MemberStatus::Unavailable(MemberProblem::DigestMismatch)
                };
            }
        }
        Err(error) if code_of(&error) == Some(ErrorCode::Cancelled) => return Err(error),
        Err(error) => {
            let problem = MemberProblem::Unreadable(format!("{error:#}"));
            for index in readable {
                statuses[index] = MemberStatus::Unavailable(problem.clone());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    static ARCHIVE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_archive_read() {
    ARCHIVE_READS.with(|reads| reads.set(reads.get() + 1));
}

#[cfg(test)]
pub(crate) fn take_archive_reads() -> usize {
    ARCHIVE_READS.with(|reads| reads.replace(0))
}

pub(crate) fn cache(store: &Store) -> ArchiveCache {
    archive_cache_for_state_root(&store.state_root)
}

pub(crate) fn member_digests(
    archive: &Path,
    requests: &[(&str, u64)],
    control: &OperationControl,
) -> Result<Vec<String>> {
    control.checkpoint()?;
    let inspected = Inspected::open(archive)?;
    for &(entry, bytes) in requests {
        if let Some(problem) = inspected.problem(entry, bytes) {
            bail!("{}", problem.reason());
        }
    }
    hash::hash_members(archive, &inspected.inspection, requests, control)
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
