use super::case_collision::{folded, HOST_KEEPS_BOTH_SPELLINGS};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(crate) struct DiskNames {
    listings: HashMap<PathBuf, HashMap<String, Vec<String>>>,
}

impl DiskNames {
    pub(crate) fn second_name(&mut self, root: &Path, destination: &str) -> Option<String> {
        self.second_name_beside(root, destination, &HashSet::new())
    }

    pub(crate) fn second_name_beside(
        &mut self,
        root: &Path,
        destination: &str,
        owned: &HashSet<String>,
    ) -> Option<String> {
        if !HOST_KEEPS_BOTH_SPELLINGS {
            return None;
        }
        self.second_spelling(root, destination, owned)
    }

    fn second_spelling(
        &mut self,
        root: &Path,
        destination: &str,
        owned: &HashSet<String>,
    ) -> Option<String> {
        let depth = destination.split('/').count();
        let mut folders = vec![String::new()];
        for (index, name) in destination.split('/').enumerate() {
            let last = index + 1 == depth;
            let wanted: String = destination
                .split('/')
                .take(index + 1)
                .collect::<Vec<_>>()
                .join("/");
            let mut found = Vec::new();
            for folder in &folders {
                for actual in self.entries(&root.join(folder), name) {
                    found.push(if folder.is_empty() {
                        actual
                    } else {
                        format!("{folder}/{actual}")
                    });
                }
            }
            if found.is_empty() {
                return None;
            }
            let wanted_exists = found.contains(&wanted);
            if last || !wanted_exists {
                let other = found
                    .iter()
                    .find(|path| **path != wanted && !owned.contains(*path));
                if last || other.is_some() {
                    return other.cloned();
                }
            }
            folders = found;
        }
        None
    }

    fn entries(&mut self, folder: &Path, name: &str) -> Vec<String> {
        self.listings
            .entry(folder.to_owned())
            .or_insert_with(|| {
                let mut names: HashMap<String, Vec<String>> = HashMap::new();
                let is_folder = fs::symlink_metadata(folder).is_ok_and(|found| found.is_dir());
                let entries = is_folder.then(|| fs::read_dir(folder).ok()).flatten();
                for entry in entries.into_iter().flatten().flatten() {
                    if let Ok(actual) = entry.file_name().into_string() {
                        names.entry(folded(&actual)).or_default().push(actual);
                    }
                }
                names
            })
            .get(&folded(name))
            .cloned()
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "disk_names_tests.rs"]
mod tests;
