use super::verified_members::member_digests;
use crate::planning::InstallPlan;
use crate::progress::OperationControl;
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::Path;

pub(super) fn selected_digests(
    archive: &Path,
    plan: &InstallPlan,
    _staging_root: &Path,
    control: &OperationControl,
) -> Result<BTreeMap<(String, String), String>> {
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
