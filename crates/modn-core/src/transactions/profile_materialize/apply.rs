use super::apply_plan::PreparedApply;
use super::plan::member_order;
use super::types::{PriorityReport, ProfileApply, WriteBack};
use crate::error::{coded, ErrorCode};
use crate::profiles::Placement;
use crate::state::Store;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use std::collections::BTreeSet;
use std::path::Path;

impl Store {
    /// Plan the active profile's priority order without writing anything.
    pub fn plan_profile_apply(&self, game: &Path, profile: Option<&str>) -> Result<ProfileApply> {
        Ok(self.prepare_apply(game, profile, None)?.report)
    }

    /// Make the game files of `profile` match its priority order.
    pub fn apply_profile(&mut self, game: &Path, profile: Option<&str>) -> Result<ProfileApply> {
        let _guard = super::super::lock_store(self)?;
        self.ensure_idle()?;
        self.apply_profile_locked(game, profile)
    }

    fn apply_profile_locked(&mut self, game: &Path, profile: Option<&str>) -> Result<ProfileApply> {
        self.apply_profile_fault_locked(game, profile, None)
    }

    fn apply_profile_fault_locked(
        &mut self,
        game: &Path,
        profile: Option<&str>,
        fault: Option<super::super::install::Fault>,
    ) -> Result<ProfileApply> {
        let prepared = self.prepare_apply(game, profile, None)?;
        if !prepared.report.active {
            return Err(inactive_profile(&prepared.report.profile));
        }
        if prepared.prepared.entries.is_empty() {
            return Ok(prepared.report);
        }
        self.execute_apply(prepared, fault)
    }

    /// Move one package and change only the stored ranks.
    pub fn move_priority(
        &mut self,
        game: &Path,
        profile: &str,
        package: &str,
        placement: &Placement,
    ) -> Result<PriorityReport> {
        let _guard = super::super::lock_store(self)?;
        self.ensure_idle()?;
        let game = self.transaction_root(game)?;
        let (profile_id, _, members) = self.priority_members(&game, profile, package)?;
        let order = reorder_members(&members, package, placement)?;
        let rank = order
            .iter()
            .position(|member| member == package)
            .map_or(1, |index| index + 1);
        self.commit_ranks(&profile_id, &order)?;
        Ok(PriorityReport {
            profile: profile.to_owned(),
            package: package.to_owned(),
            rank,
            applied: false,
            changes: Vec::new(),
            dry_run: false,
        })
    }

    /// Move one package and optionally apply the new order in the same run.
    pub fn set_priority_applied(
        &mut self,
        game: &Path,
        profile: &str,
        package: &str,
        placement: &Placement,
        apply: bool,
    ) -> Result<PriorityReport> {
        let _guard = super::super::lock_store(self)?;
        self.ensure_idle()?;
        self.set_priority_applied_locked(game, profile, package, placement, apply, None)
    }

    #[cfg(test)]
    pub(in crate::transactions) fn set_priority_applied_with_fault_locked(
        &mut self,
        game: &Path,
        profile: &str,
        package: &str,
        placement: &Placement,
        apply: bool,
        fault: Option<super::super::install::Fault>,
    ) -> Result<PriorityReport> {
        self.set_priority_applied_locked(game, profile, package, placement, apply, fault)
    }

    fn set_priority_applied_locked(
        &mut self,
        game: &Path,
        profile: &str,
        package: &str,
        placement: &Placement,
        apply: bool,
        fault: Option<super::super::install::Fault>,
    ) -> Result<PriorityReport> {
        let game = self.transaction_root(game)?;
        let (profile_id, active, members) = self.priority_members(&game, profile, package)?;
        let order = reorder_members(&members, package, placement)?;
        let rank = order
            .iter()
            .position(|member| member == package)
            .map_or(1, |index| index + 1);
        let mut report = PriorityReport {
            profile: profile.to_owned(),
            package: package.to_owned(),
            rank,
            applied: false,
            changes: Vec::new(),
            dry_run: false,
        };
        if !apply {
            self.commit_ranks(&profile_id, &order)?;
            return Ok(report);
        }
        if !active {
            self.commit_ranks(&profile_id, &order)?;
            return Err(inactive_profile(profile));
        }
        let prepared = self.prepare_apply(&game, Some(profile), Some(&order))?;
        report.applied = true;
        report.changes = prepared.report.changes.clone();
        if prepared.prepared.entries.is_empty() {
            self.commit_ranks(&profile_id, &order)?;
            return Ok(report);
        }
        self.execute_apply(prepared, fault)?;
        Ok(report)
    }

    /// Plan one priority move, including the file changes `--apply` would make.
    pub fn plan_priority(
        &self,
        game: &Path,
        profile: &str,
        package: &str,
        placement: &Placement,
        dry_run: bool,
    ) -> Result<PriorityReport> {
        let game = self.transaction_root(game)?;
        let (_, _, members) = self.priority_members(&game, profile, package)?;
        let order = reorder_members(&members, package, placement)?;
        let rank = order
            .iter()
            .position(|member| member == package)
            .map_or(1, |index| index + 1);
        let prepared = self.prepare_apply(&game, Some(profile), Some(&order))?;
        Ok(PriorityReport {
            profile: prepared.report.profile,
            package: package.to_owned(),
            rank,
            applied: false,
            changes: prepared.report.changes,
            dry_run,
        })
    }

    /// Plan a complete priority order, with the first package as the winner,
    /// without writing anything.
    pub fn plan_profile_order(
        &self,
        game: &Path,
        profile: &str,
        order: &[String],
    ) -> Result<ProfileApply> {
        let game = self.transaction_root(game)?;
        self.require_member_order(&game, profile, order)?;
        Ok(self
            .prepare_apply(&game, Some(profile), Some(order))?
            .report)
    }

    /// Store a complete priority order and make the game files follow it.
    ///
    /// The ranks and the files change together or not at all. An inactive
    /// profile only gets the new ranks.
    pub fn set_profile_order(
        &mut self,
        game: &Path,
        profile: &str,
        order: &[String],
    ) -> Result<ProfileApply> {
        let _guard = super::super::lock_store(self)?;
        self.ensure_idle()?;
        self.set_profile_order_locked(game, profile, order, None)
    }

    pub(in crate::transactions) fn set_profile_order_locked(
        &mut self,
        game: &Path,
        profile: &str,
        order: &[String],
        fault: Option<super::super::install::Fault>,
    ) -> Result<ProfileApply> {
        let game = self.transaction_root(game)?;
        let profile_id = self.require_member_order(&game, profile, order)?;
        let prepared = self.prepare_apply(&game, Some(profile), Some(order))?;
        if prepared.prepared.entries.is_empty() {
            self.commit_ranks(&profile_id, order)?;
            return Ok(prepared.report);
        }
        self.execute_apply(prepared, fault)
    }

    fn require_member_order(&self, game: &Path, profile: &str, order: &[String]) -> Result<String> {
        let (profile_id, _, members) = self.profile_members(game, profile)?;
        let named: BTreeSet<&String> = order.iter().collect();
        if named.len() != order.len() || named != members.iter().collect() {
            return Err(coded(
                ErrorCode::InvalidArguments,
                format!(
                    "the order must name each of the {} package(s) of profile {profile:?} once; run 'modn profile list'",
                    members.len()
                ),
            ));
        }
        Ok(profile_id)
    }

    fn priority_members(
        &self,
        game: &Path,
        profile: &str,
        package: &str,
    ) -> Result<(String, bool, Vec<String>)> {
        let found = self.profile_members(game, profile)?;
        if !found.2.iter().any(|member| member == package) {
            return Err(coded(
                ErrorCode::PackageNotFound,
                format!("package {package:?} is not in profile {profile:?}"),
            ));
        }
        Ok(found)
    }

    fn profile_members(&self, game: &Path, profile: &str) -> Result<(String, bool, Vec<String>)> {
        let game_text = game.to_string_lossy();
        let row: Option<(String, i64)> = self
            .connection
            .query_row(
                "SELECT id, active FROM profiles WHERE game_path=?1 AND name=?2",
                params![game_text.as_ref(), profile],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((profile_id, active)) = row else {
            return Err(coded(
                ErrorCode::ProfileNotFound,
                format!("profile {profile:?} does not exist for {}", game.display()),
            ));
        };
        let members = member_order(&self.connection, &profile_id)?;
        Ok((profile_id, active != 0, members))
    }

    fn commit_ranks(&mut self, profile_id: &str, order: &[String]) -> Result<()> {
        let write_back = WriteBack::Ranks {
            profile_id: profile_id.to_owned(),
            order: order.to_vec(),
        };
        let tx = self.connection.transaction()?;
        write_back.apply_state(&tx)?;
        tx.commit()?;
        Ok(())
    }

    fn execute_apply(
        &mut self,
        prepared: PreparedApply,
        fault: Option<super::super::install::Fault>,
    ) -> Result<ProfileApply> {
        let PreparedApply { report, prepared } = prepared;
        super::execute::execute_materialize(self, &prepared, fault)?;
        Ok(report)
    }
}

fn reorder_members(
    members: &[String],
    package: &str,
    placement: &Placement,
) -> Result<Vec<String>> {
    if let Placement::Before(other) | Placement::After(other) = placement {
        if other == package {
            return Ok(members.to_vec());
        }
    }
    let mut members = members.to_vec();
    let from = members
        .iter()
        .position(|member| member == package)
        .ok_or_else(|| {
            coded(
                ErrorCode::PackageNotFound,
                format!("package {package:?} is not in the profile"),
            )
        })?;
    members.remove(from);
    let count = members.len() + 1;
    let target = match placement {
        Placement::Rank(rank) => {
            let rank = usize::try_from(*rank).unwrap_or(0);
            if rank == 0 || rank > count {
                return Err(coded(
                    ErrorCode::InvalidArguments,
                    format!("rank {rank} is outside 1..={count}"),
                ));
            }
            rank - 1
        }
        Placement::Before(other) => members
            .iter()
            .position(|member| member == other)
            .ok_or_else(|| package_not_in_profile(other))?,
        Placement::After(other) => {
            members
                .iter()
                .position(|member| member == other)
                .ok_or_else(|| package_not_in_profile(other))?
                + 1
        }
    };
    members.insert(target.min(members.len()), package.to_owned());
    Ok(members)
}

fn package_not_in_profile(package: &str) -> anyhow::Error {
    coded(
        ErrorCode::PackageNotFound,
        format!("package {package:?} is not in the profile"),
    )
}

fn inactive_profile(profile: &str) -> anyhow::Error {
    coded(
        ErrorCode::ProfileFailed,
        format!(
            "PROFILE_FAILED: profile {profile:?} is not active; its ranks change, but game files still follow the active profile"
        ),
    )
}
