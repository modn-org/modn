use super::manifest::{file_key, DeployChangeAction, DeployFileChange};
use super::operation::DeployOperation;
use super::plan::DeployPlan;
use super::snapshot::digest_file;
use super::walk::walk_output_files;
use super::GeneratedFileRecord;
use crate::error::{coded, ErrorCode};
use crate::transactions::ownership_key;
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Prepared {
    pub(super) changed: Vec<DeployFileChange>,
    pub(super) generated: Vec<GeneratedFileRecord>,
}

struct AfterFile {
    blake3: String,
    bytes: u64,
}

pub(super) fn prepare(operation: &DeployOperation<'_>, plan: &DeployPlan) -> Result<Prepared> {
    let manifest = operation.manifest();
    let files = walk_output_files(&plan.installation, &plan.outputs)?;
    let mut after: BTreeMap<(String, String), AfterFile> = BTreeMap::new();
    for file in files {
        let (blake3, bytes) = digest_file(&file.path)
            .with_context(|| format!("cannot digest {}", file.path.display()))?;
        after.insert((file.root, file.relative), AfterFile { blake3, bytes });
    }
    let before: BTreeMap<(String, String), String> = manifest
        .files
        .iter()
        .map(|file| (file_key(file), file.blake3.clone()))
        .collect();
    let mut changed = Vec::new();
    for ((root, path), file) in &after {
        match before.get(&(root.clone(), path.clone())) {
            None => changed.push(DeployFileChange {
                root: root.clone(),
                path: path.clone(),
                action: DeployChangeAction::Created,
                blake3_before: None,
                blake3_after: Some(file.blake3.clone()),
                bytes_after: Some(file.bytes),
            }),
            Some(previous) if *previous != file.blake3 => changed.push(DeployFileChange {
                root: root.clone(),
                path: path.clone(),
                action: DeployChangeAction::Replaced,
                blake3_before: Some(previous.clone()),
                blake3_after: Some(file.blake3.clone()),
                bytes_after: Some(file.bytes),
            }),
            Some(_) => {}
        }
    }
    for ((root, path), blake3) in &before {
        if !after.contains_key(&(root.clone(), path.clone())) {
            changed.push(DeployFileChange {
                root: root.clone(),
                path: path.clone(),
                action: DeployChangeAction::Deleted,
                blake3_before: Some(blake3.clone()),
                blake3_after: None,
                bytes_after: None,
            });
        }
    }
    refuse_managed_overlap(operation, &after, &changed)?;
    let generated = after
        .into_iter()
        .map(|((root, relative_path), file)| GeneratedFileRecord {
            root,
            relative_path,
            deploy_id: manifest.id.clone(),
            blake3: file.blake3,
            bytes: file.bytes,
        })
        .collect();
    Ok(Prepared { changed, generated })
}

fn refuse_managed_overlap(
    operation: &DeployOperation<'_>,
    after: &BTreeMap<(String, String), AfterFile>,
    changed: &[DeployFileChange],
) -> Result<()> {
    let managed = operation.managed_file_keys()?;
    let mut touched: BTreeSet<(String, String)> = BTreeSet::new();
    for (root, path) in after.keys() {
        touched.insert((root.clone(), ownership_key(path)));
    }
    for change in changed {
        touched.insert((change.root.clone(), ownership_key(&change.path)));
    }
    if let Some((root, key)) = managed.intersection(&touched).next() {
        return Err(coded(
            ErrorCode::DeployOutputUnsafe,
            format!(
                "DEPLOY_OUTPUT_UNSAFE: deploy output {root}:{key} overlaps a manager-owned file; the pre-run state was restored"
            ),
        ));
    }
    Ok(())
}
