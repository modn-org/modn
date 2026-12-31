use super::journal::Roots;
use super::validation::owned_paths;
use crate::error::{coded, ErrorCode};
use crate::planning::case_collision;
use crate::planning::disk_names::DiskNames;
use crate::state::{RootKind, Store};
use anyhow::Result;
use std::collections::HashSet;
use std::path::Path;

pub(super) struct NewPaths {
    disk: DiskNames,
    owned_in_game: HashSet<String>,
    owned_in_content: HashSet<String>,
}

impl NewPaths {
    pub(super) fn of(store: &Store, game: &Path) -> Result<Self> {
        Ok(Self {
            disk: DiskNames::default(),
            owned_in_game: owned_names(store, game, RootKind::Game)?,
            owned_in_content: owned_names(store, game, RootKind::Content)?,
        })
    }

    pub(super) fn require_one_spelling(
        &mut self,
        roots: &Roots,
        root: RootKind,
        destination: &str,
    ) -> Result<()> {
        let owned = match root {
            RootKind::Game => &self.owned_in_game,
            RootKind::Content => &self.owned_in_content,
        };
        let found = self
            .disk
            .second_name_beside(roots.path(root)?, destination, owned);
        match found {
            Some(found) => Err(coded(
                ErrorCode::Conflict,
                format!(
                    "{}: {}",
                    case_collision::CODE,
                    case_collision::same_name_message(destination, &found)
                ),
            )),
            None => Ok(()),
        }
    }
}

fn owned_names(store: &Store, game: &Path, root: RootKind) -> Result<HashSet<String>> {
    let mut names = HashSet::new();
    for table in ["file_claims", "managed_directories"] {
        for path in owned_paths(store, game, root, "relative_path", table, None)? {
            names.extend(case_collision::prefixes(&path).map(str::to_owned));
        }
    }
    Ok(names)
}
