use super::ownership_key;
use crate::planning::InstallPlan;
use crate::profile_priority;
use crate::state::Store;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use std::collections::BTreeSet;
use std::path::Path;

pub(super) fn path_key(root: &str, destination: &str) -> String {
    format!("{root}:{}", ownership_key(destination))
}

pub(super) enum Standing {
    Active { outranked: BTreeSet<String> },
    Inactive,
}

impl Standing {
    pub(super) fn of(store: &Store, game: &Path, package_id: &str) -> Result<Self> {
        let game_path = game.to_string_lossy();
        let member: Option<(String, i64, bool)> = store
            .connection
            .query_row(
                "SELECT member.profile_id, member.priority, member.enabled
                 FROM profile_packages member
                 JOIN profiles profile ON profile.id = member.profile_id
                 WHERE member.package_id=?1 AND profile.game_path=?2 AND profile.active=1",
                params![package_id, game_path.as_ref()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((profile_id, priority, enabled)) = member else {
            let elsewhere: bool = store.connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM profile_packages WHERE package_id=?1)",
                [package_id],
                |row| row.get(0),
            )?;
            return Ok(if elsewhere {
                Self::Inactive
            } else {
                Self::Active {
                    outranked: BTreeSet::new(),
                }
            });
        };
        if !enabled {
            return Ok(Self::Inactive);
        }
        let outranked =
            profile_priority::profile_paths(&store.connection, &game_path, &profile_id)?
                .iter()
                .filter(|path| {
                    let winner = path.winner();
                    winner.package_id != package_id && winner.priority > priority
                })
                .map(|path| format!("{}:{}", path.root, path.path_key))
                .collect();
        Ok(Self::Active { outranked })
    }

    pub(super) fn writes(&self, root: &str, destination: &str) -> bool {
        match self {
            Self::Active { outranked } => !outranked.contains(&path_key(root, destination)),
            Self::Inactive => false,
        }
    }

    pub(super) fn written_paths(&self, plan: &InstallPlan) -> BTreeSet<String> {
        plan.operations
            .iter()
            .filter(|operation| self.writes(&operation.root, &operation.destination))
            .map(|operation| path_key(&operation.root, &operation.destination))
            .collect()
    }
}
