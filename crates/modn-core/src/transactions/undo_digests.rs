use super::staging::{hash_zip_members, stage_plan};
use crate::archive::ArchiveFormat;
use crate::planning::InstallPlan;
use crate::progress::OperationControl;
use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::path::Path;

pub(super) fn selected_digests(
    archive: &Path,
    plan: &InstallPlan,
    staging_root: &Path,
    control: &OperationControl,
) -> Result<BTreeMap<(String, String), String>> {
    control.checkpoint()?;
    let inspection = crate::archive::inspect(archive)?;
    match inspection.format {
        ArchiveFormat::Zip => {
            let requests: Vec<(&str, u64)> = plan
                .operations
                .iter()
                .map(|operation| (operation.source.as_str(), operation.bytes))
                .collect();
            let hashes = hash_zip_members(archive, &inspection, &requests, control)?;
            Ok(plan
                .operations
                .iter()
                .zip(hashes)
                .map(|(operation, digest)| {
                    (
                        (operation.root.clone(), operation.destination.clone()),
                        digest,
                    )
                })
                .collect())
        }
        ArchiveFormat::SevenZ => {
            let staging = tempfile::Builder::new()
                .prefix("undo-check-")
                .tempdir_in(staging_root)?;
            let files = stage_plan(archive, &inspection, plan, staging.path(), control)?;
            Ok(files
                .into_iter()
                .map(|file| {
                    (
                        (file.root.label().to_owned(), file.destination),
                        file.blake3,
                    )
                })
                .collect())
        }
        _ => bail!("archive format cannot be installed"),
    }
}
