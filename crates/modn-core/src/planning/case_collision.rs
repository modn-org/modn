use super::types::{InstallPlan, PlanIssue, PlanStatus};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub(crate) const CODE: &str = "CASE_COLLISION";

// Proton gives the game a case-insensitive view of a case-sensitive disk, so
// two spellings of one name hide each other from the game.
pub(crate) const HOST_KEEPS_BOTH_SPELLINGS: bool = cfg!(target_os = "linux");

pub(super) fn folded(name: &str) -> String {
    name.chars().flat_map(char::to_uppercase).collect()
}

pub(crate) fn existing_spelling(parent: &Path, name: &str) -> Option<String> {
    let key = folded(name);
    fs::read_dir(parent)
        .ok()?
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .find(|actual| actual != name && folded(actual) == key)
}

pub(crate) fn message(path: &str) -> String {
    format!(
        "{path} differs only in upper and lower case from a name that another file uses. The game reads both as one name, and Linux keeps them apart."
    )
}

pub(crate) fn same_name_message(path: &str, found: &str) -> String {
    format!(
        "{path} differs only in upper and lower case from {found}, which is already there. The game reads both as one name, and Linux keeps them apart. Rename or remove {found} first."
    )
}

pub(crate) fn block_across<'a>(plans: impl Iterator<Item = &'a mut InstallPlan>) {
    if !HOST_KEEPS_BOTH_SPELLINGS {
        return;
    }
    let mut known = Spellings::default();
    for plan in plans {
        for operation in &plan.operations {
            if known.conflicts(&operation.root, &operation.destination) {
                plan.blockers.push(PlanIssue {
                    code: CODE.into(),
                    message: message(&operation.destination),
                    executable: None,
                });
                plan.status = PlanStatus::Blocked;
            } else {
                known.insert(&operation.root, &operation.destination);
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Spellings(BTreeMap<String, String>);

impl Spellings {
    pub(crate) fn conflicts(&self, root: &str, path: &str) -> bool {
        prefixes(path).any(|prefix| {
            self.0
                .get(&key(root, prefix))
                .is_some_and(|known| known != prefix)
        })
    }

    pub(crate) fn insert(&mut self, root: &str, path: &str) {
        for prefix in prefixes(path) {
            self.0
                .entry(key(root, prefix))
                .or_insert_with(|| prefix.to_owned());
        }
    }
}

fn key(root: &str, path: &str) -> String {
    format!("{root}:{}", folded(path))
}

pub(crate) fn prefixes(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/')
        .map(|(index, _)| &path[..index])
        .chain(std::iter::once(path))
}

#[cfg(test)]
#[path = "case_collision_tests.rs"]
mod tests;
