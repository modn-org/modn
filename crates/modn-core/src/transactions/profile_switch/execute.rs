use super::super::journal::{
    self, JournalAction, JournalFile, JournalStatus, NewJournal, ReplacedFile,
};
use super::super::verified_members::{Member, VerifiedMembers};
use super::super::witness::PlaceFailure;
use super::plan::{prepare, PreparedSwitch, Remove, Write};
use super::ProfileSwitchPlan;
use crate::error::ErrorCode;
use crate::progress::{OperationControl, ProgressEvent};
use crate::state::Store;
use anyhow::{bail, Context, Result};
use rusqlite::params;
use std::fs;
use std::path::Path;
use tempfile::Builder;

/// How one profile switch is controlled and reported.
///
/// Progress arrives through the control's reporter, as it does for an
/// install: `extract`, then `stage`, then `commit`. A cancellation before the
/// `commit` event stops the switch with [`ErrorCode::Cancelled`] and rolls it
/// back.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct ProfileSwitchOptions {
    /// Cancellation and progress control of this switch.
    pub control: OperationControl,
}

impl ProfileSwitchOptions {
    /// Options that report to `control` and follow its cancellation.
    #[must_use]
    pub fn new(control: OperationControl) -> Self {
        Self { control }
    }
}

/// The committed state and counts of one profile switch.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProfileSwitchOutcome {
    /// The plan that the switch executed.
    pub plan: ProfileSwitchPlan,
    /// Transaction identifier, also the history operation identifier.
    pub transaction_id: String,
    /// Number of managed paths the switch removed.
    pub removed: usize,
    /// Number of managed paths the switch wrote or replaced.
    pub written: usize,
    /// Number of managed paths whose bytes already matched the target.
    pub unchanged: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SwitchFault {
    AfterJournal,
    AfterQuarantines(usize),
    AfterMoves,
    AfterCommit,
    CancelAfterMoves,
}

/// Switch `game` from its active profile to `target`.
///
/// The routine takes the transaction lock, re-runs the read-only plan under
/// it, and changes nothing when a refusal, a cancellation or a write failure
/// happens before the commit point.
///
/// # Errors
///
/// Returns the plan refusals (`PENDING_TRANSACTION`, `PROFILE_NOT_FOUND`,
/// `PROFILE_ACTIVE`, `PROFILE_DRIFT`, `PROFILE_ARCHIVE_MISSING`, `CONFLICT`)
/// before any write, [`ErrorCode::Cancelled`] for a cancellation before the
/// commit point, and an I/O or state error when staging or the commit fails.
pub fn profile_switch(
    store: &mut Store,
    game: &Path,
    target: &str,
    options: ProfileSwitchOptions,
) -> Result<ProfileSwitchOutcome> {
    let _guard = super::super::lock_store(store)?;
    switch_locked(store, game, target, options, None)
}

#[cfg(test)]
pub(super) fn switch_with_fault(
    store: &mut Store,
    game: &Path,
    target: &str,
    options: ProfileSwitchOptions,
    fault: SwitchFault,
) -> Result<ProfileSwitchOutcome> {
    let _guard = super::super::lock_store(store)?;
    switch_locked(store, game, target, options, Some(fault))
}

fn switch_locked(
    store: &mut Store,
    game: &Path,
    target: &str,
    options: ProfileSwitchOptions,
    fault: Option<SwitchFault>,
) -> Result<ProfileSwitchOutcome> {
    let prepared = prepare(store, game, target)?;
    let control = options.control;
    store.set_control(control.clone());
    control.advance(ProgressEvent::Extract { package: None })?;
    let staging = Builder::new()
        .prefix("txn-")
        .tempdir_in(&store.state_root)?;
    let id = staging
        .path()
        .file_name()
        .context("missing transaction id")?
        .to_string_lossy()
        .to_string();
    let staged = match stage_writes(store, &prepared, staging.path(), &control) {
        Ok(()) => {
            control.advance(ProgressEvent::Stage { package: None })?;
            Ok(())
        }
        Err(error) => Err(error),
    };
    if let Err(error) = staged {
        drop(staging);
        return rollback(store, error, fault);
    }
    if let Err(error) = insert_journal(store, &id, &prepared) {
        return rollback(store, error, fault);
    }
    let _staging = staging.keep();
    simulate(fault, SwitchFault::AfterJournal)?;
    let attempt = place(store, &prepared, &id, &control, fault).and_then(|()| {
        control.advance(ProgressEvent::Commit { package: None })?;
        store.commit_profile_switch(&id, &prepared).map(|_| ())
    });
    match attempt {
        Ok(()) => {}
        Err(error) => return rollback(store, error, fault),
    }
    simulate(fault, SwitchFault::AfterCommit)?;
    store
        .recover_locked()
        .context("profile switch committed; cleanup incomplete, run 'modn recover'")?;
    Ok(outcome(prepared, id))
}

fn outcome(prepared: PreparedSwitch, transaction_id: String) -> ProfileSwitchOutcome {
    ProfileSwitchOutcome {
        removed: prepared.plan.remove.len(),
        written: prepared.plan.write.len(),
        unchanged: prepared.plan.unchanged,
        plan: prepared.plan,
        transaction_id,
    }
}

fn rollback(
    store: &mut Store,
    error: anyhow::Error,
    fault: Option<SwitchFault>,
) -> Result<ProfileSwitchOutcome> {
    if fault.is_some() && crate::error::code_of(&error) != Some(ErrorCode::Cancelled) {
        return Err(error);
    }
    Err(store.roll_back(error, "profile switch recovery"))
}

fn stage_writes(
    store: &Store,
    prepared: &PreparedSwitch,
    staging: &Path,
    control: &OperationControl,
) -> Result<()> {
    let mut members = VerifiedMembers::new(store);
    for write in &prepared.writes {
        control.checkpoint()?;
        let member = Member {
            package_id: &write.package_id,
            destination: &write.relative_path,
            archive_entry: &write.archive_entry,
            bytes: write.bytes,
            blake3: &write.blake3,
        };
        members.stage_member(member, staging, write.ordinal, control)?;
        control.checkpoint()?;
    }
    Ok(())
}

fn insert_journal(store: &mut Store, id: &str, prepared: &PreparedSwitch) -> Result<()> {
    let game = prepared.game.to_string_lossy();
    let tx = store.connection.transaction()?;
    journal::open(
        &tx,
        &NewJournal {
            id,
            action: JournalAction::ProfileSwitch,
            status: JournalStatus::Pending,
            game: &prepared.game,
            package_id: "",
            archive_blake3: None,
        },
    )?;
    tx.execute(
        "INSERT INTO pending_profile_switches(transaction_id,game_path,from_profile,to_profile)
         VALUES (?1,?2,?3,?4)",
        params![id, game.as_ref(), prepared.from.name, prepared.to.name],
    )?;
    let files: Vec<JournalFile> = prepared
        .writes
        .iter()
        .map(|write| JournalFile {
            ordinal: write.ordinal,
            root: write.root,
            destination: write.relative_path.clone(),
            archive_entry: write.archive_entry.clone(),
            blake3: write.blake3.clone(),
            bytes: write.bytes,
        })
        .collect();
    journal::record_files(&tx, id, &files)?;
    for (file, _) in replaced_files(prepared) {
        journal::record_replaced(&tx, id, &file)?;
    }
    tx.commit()?;
    Ok(())
}

fn replaced_files(prepared: &PreparedSwitch) -> impl Iterator<Item = (ReplacedFile<'_>, &Path)> {
    let replaced = prepared.writes.iter().filter_map(|write| {
        let file = ReplacedFile {
            ordinal: write.ordinal,
            root: write.root,
            destination: &write.relative_path,
            package_id: write.replaces.as_deref()?,
            blake3: write.replaces_blake3.as_deref()?,
            bytes: write.replaces_bytes?,
        };
        Some((file, write.target.as_path()))
    });
    let removed = prepared.removes.iter().map(|remove: &Remove| {
        let file = ReplacedFile {
            ordinal: remove.ordinal,
            root: remove.root,
            destination: &remove.relative_path,
            package_id: &remove.package_id,
            blake3: &remove.blake3,
            bytes: remove.bytes,
        };
        (file, remove.target.as_path())
    });
    replaced.chain(removed)
}

fn place(
    store: &mut Store,
    prepared: &PreparedSwitch,
    id: &str,
    control: &OperationControl,
    fault: Option<SwitchFault>,
) -> Result<()> {
    for (index, (file, target)) in replaced_files(prepared).enumerate() {
        control.checkpoint()?;
        quarantine(target, id, file.ordinal, file.blake3)?;
        simulate(fault, SwitchFault::AfterQuarantines(index + 1))?;
    }
    for write in &prepared.writes {
        control.checkpoint()?;
        place_write(store, &prepared.roots, id, write)?;
    }
    if fault == Some(SwitchFault::CancelAfterMoves) {
        control.token().cancel();
    }
    simulate(fault, SwitchFault::AfterMoves)
}

fn quarantine(dest: &Path, id: &str, ordinal: usize, blake3: &str) -> Result<()> {
    let metadata = fs::symlink_metadata(dest).with_context(|| {
        format!(
            "PROFILE_DRIFT: a managed file is missing during the profile switch; run 'modn doctor': {}",
            dest.display()
        )
    })?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        bail!(
            "PROFILE_DRIFT: a managed path is not a regular file during the profile switch; run 'modn doctor': {}",
            dest.display()
        );
    }
    if journal::digest(dest)? != blake3 {
        bail!(
            "PROFILE_DRIFT: a managed file changed during the profile switch; run 'modn doctor': {}",
            dest.display()
        );
    }
    let backup = journal::backup_path(dest, id, ordinal)?;
    if !super::super::witness::keep(dest, &backup, blake3)? {
        bail!(
            "PROFILE_DRIFT: a managed file changed while it was backed up: {}",
            dest.display()
        );
    }
    fs::remove_file(dest)?;
    Ok(())
}

fn place_write(store: &mut Store, roots: &journal::Roots, id: &str, write: &Write) -> Result<()> {
    store.create_parents(id, roots, write.root, &write.relative_path)?;
    let temp = journal::temp_path(&write.target, id, write.ordinal)?;
    let staged = store
        .state_root
        .join(id)
        .join(format!("{}.bin", write.ordinal));
    let placed =
        super::super::witness::place(&staged, &temp, &write.target, write.bytes, &write.blake3)?;
    match placed {
        Ok(()) => Ok(()),
        Err(PlaceFailure::StagedSize) => bail!(
            "profile switch staging size mismatch for {}",
            write.relative_path
        ),
        Err(PlaceFailure::StagedDigest) => bail!(
            "profile switch staging digest mismatch for {}",
            write.relative_path
        ),
        Err(PlaceFailure::DestinationDigest) => bail!(
            "profile switch destination digest mismatch: {}",
            write.target.display()
        ),
    }
}

fn simulate(fault: Option<SwitchFault>, point: SwitchFault) -> Result<()> {
    if fault.is_some_and(|fault| fault == point) {
        bail!("injected profile switch stop at {point:?}");
    }
    Ok(())
}
