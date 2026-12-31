use super::verified_members::member_digests;
use crate::planning::InstallPlan;
use crate::progress::OperationControl;
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::Path;

type Digests = BTreeMap<(String, String), String>;

/// Whether the files `actual` of `plan` restore the recorded files `expected`.
pub(super) fn restores(plan: &InstallPlan, expected: &Digests, actual: &Digests) -> bool {
    let recorded = expected
        .keys()
        .map(|(root, destination)| (root.as_str(), destination.as_str()))
        .collect();
    plan.matches_record(&recorded)
        && expected.iter().all(|(file, digest)| {
            actual
                .get(file)
                .map_or(plan.kept_settings.contains(&file.1), |found| {
                    found == digest
                })
        })
}

pub(super) fn selected_digests(
    archive: &Path,
    plan: &InstallPlan,
    _staging_root: &Path,
    control: &OperationControl,
) -> Result<Digests> {
    let requests: Vec<(&str, u64)> = plan
        .operations
        .iter()
        .map(|operation| (operation.source.as_str(), operation.bytes))
        .collect();
    let digests = member_digests(archive, &requests, control)?;
    Ok(plan
        .operations
        .iter()
        .zip(digests)
        .map(|(operation, digest)| {
            (
                (operation.root.clone(), operation.destination.clone()),
                digest,
            )
        })
        .collect())
}
