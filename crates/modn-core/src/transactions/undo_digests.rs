use super::staging::{hash_zip_member, stage_plan};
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
            let mut digests = BTreeMap::new();
            for operation in &plan.operations {
                control.checkpoint()?;
                let digest = hash_zip_member(
                    archive,
                    &inspection,
                    &operation.source,
                    operation.bytes,
                    control,
                )?;
                digests.insert(
                    (operation.root.clone(), operation.destination.clone()),
                    digest,
                );
            }
            Ok(digests)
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
