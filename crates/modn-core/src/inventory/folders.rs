use super::scan_root_path;
use crate::integrity::{self, PathState};
use crate::scan::{DetectedMod, IntegrityStatus, OwnedFileCheck, ScanRoot};
use crate::transactions::ownership_key;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

type Records<'a> = BTreeMap<String, &'a OwnedFileCheck>;

pub(super) fn attribute(
    mods: &mut [DetectedMod],
    owned_files: &[OwnedFileCheck],
    game: &Path,
    content: Option<&Path>,
) {
    let mut owned_by_root: HashMap<ScanRoot, Records> = HashMap::new();
    for owned in owned_files {
        owned_by_root
            .entry(owned.root)
            .or_default()
            .insert(ownership_key(&owned.relative_path), owned);
    }
    for detected in mods.iter_mut().filter(|detected| !detected.managed) {
        let (Some(base), Some(owned)) = (
            scan_root_path(detected.root, game, content),
            owned_by_root.get(&detected.root),
        ) else {
            continue;
        };
        let relative = detected.relative_path.to_string_lossy().replace('\\', "/");
        let prefix = format!("{}/", ownership_key(&relative));
        let recorded: Records = below(owned, &prefix)
            .map(|(key, owned)| (key.clone(), *owned))
            .collect();
        if recorded.is_empty() {
            continue;
        }
        let (PathState::Present, folder) = integrity::checked_path(base, &relative, true) else {
            continue;
        };
        if !holds_only(&folder, &relative, &recorded) {
            continue;
        }
        detected.managed = true;
        detected.integrity = Some(
            if recorded.values().all(|owned| owned.status.is_in_place()) {
                IntegrityStatus::Intact
            } else {
                IntegrityStatus::Modified
            },
        );
        let mut packages = recorded.values().map(|owned| &owned.package_id);
        let first = packages.next();
        if packages.all(|package| Some(package) == first) {
            detected.package_id = first.cloned();
        }
    }
}

fn below<'a, 'b>(
    records: &'a Records<'b>,
    prefix: &'a str,
) -> impl Iterator<Item = (&'a String, &'a &'b OwnedFileCheck)> {
    records
        .range(prefix.to_owned()..)
        .take_while(move |(key, _)| key.starts_with(prefix))
}

fn holds_only(folder: &Path, relative: &str, recorded: &Records) -> bool {
    let mut remaining = recorded.clone();
    let mut folders = vec![(folder.to_path_buf(), relative.to_owned())];
    while let Some((folder, relative)) = folders.pop() {
        let Ok(entries) = fs::read_dir(folder) else {
            return false;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                return false;
            };
            let (Ok(kind), Some(name)) = (
                entry.file_type(),
                entry.file_name().to_str().map(str::to_owned),
            ) else {
                return false;
            };
            let relative = format!("{relative}/{name}");
            let key = ownership_key(&relative);
            if kind.is_dir() && below(recorded, &format!("{key}/")).next().is_some() {
                folders.push((entry.path(), relative));
            } else if !kind.is_file() || remaining.remove(&key).is_none() {
                return false;
            }
        }
    }
    remaining.len() < recorded.len()
}
