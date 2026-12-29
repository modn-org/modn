use super::catalog::{CatalogInstall, CatalogRelease};
use super::journal::{lock_store, ManagedPackage};
use super::native_injector::NativeInjectorPolicy;
use crate::planning::InstallPlan;
use crate::progress::{enter_critical_section, ProgressEvent};
use crate::state::Store;
use anyhow::{anyhow, bail, Context, Result};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use tempfile::Builder;

/// One stack member: a verified archive, its catalog release and approvals.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct StackMember {
    /// Archive whose digest the caller verified against the release manifest.
    pub archive: PathBuf,
    pub release: CatalogRelease,
    /// Tool executables the user approved for this member.
    pub approved_executables: Vec<String>,
}

#[expect(missing_docs, reason = "Method names state their behavior")]
impl StackMember {
    #[must_use]
    pub fn new(
        archive: PathBuf,
        release: CatalogRelease,
        approved_executables: Vec<String>,
    ) -> Self {
        Self {
            archive,
            release,
            approved_executables,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum StackKind {
    Install,
    UndoRestore,
}

impl StackKind {
    const fn label(self) -> &'static str {
        match self {
            Self::Install => "stack",
            Self::UndoRestore => "undo",
        }
    }

    fn rolled_back(self, count: usize) -> String {
        match self {
            Self::Install => format!("rolled back {count} package(s) installed by this stack"),
            Self::UndoRestore => format!("undo rolled back {count} restored package(s)"),
        }
    }

    const fn not_finalized(self) -> &'static str {
        match self {
            Self::Install => {
                "installation stack not finalized; 'modn recover' rolls back all of its packages"
            }
            Self::UndoRestore => {
                "undo not finalized; 'modn recover' rolls back all restored packages"
            }
        }
    }
}

pub(super) fn close_stack(connection: &Connection, id: &str) -> Result<()> {
    connection.execute("DELETE FROM pending_stack_packages WHERE stack_id=?1", [id])?;
    connection.execute("DELETE FROM pending_stacks WHERE id=?1", [id])?;
    Ok(())
}

impl Store {
    /// Install `members` in order, as one unit, under one transaction lock.
    ///
    /// `plan` proposes each member's operations just before it is installed,
    /// so game policy sees the files of earlier members. Each proposal is
    /// validated as for a single catalog install, and each member's
    /// dependencies must be ready when its turn comes. Any failure uninstalls
    /// the members already installed by this stack, newest first.
    pub fn install_catalog_stack(
        &mut self,
        game: &Path,
        members: &[StackMember],
        policy: NativeInjectorPolicy,
        plan: impl FnMut(&Store, &StackMember) -> Result<InstallPlan>,
    ) -> Result<Vec<ManagedPackage>> {
        let context = super::withdrawal::TransactionContext::begin(self);
        context
            .store
            .install_catalog_stack_scoped(game, members, policy, plan)
    }

    fn install_catalog_stack_scoped(
        &mut self,
        game: &Path,
        members: &[StackMember],
        policy: NativeInjectorPolicy,
        mut plan: impl FnMut(&Store, &StackMember) -> Result<InstallPlan>,
    ) -> Result<Vec<ManagedPackage>> {
        for member in members {
            member.release.ensure_native_injector_allowed(policy)?;
        }
        let _guard = lock_store(self)?;
        self.ensure_idle()?;
        let game = self.transaction_root(game)?;
        if members.is_empty() {
            bail!("installation stack is empty");
        }
        self.control.checkpoint()?;
        self.run_stack(
            &game,
            StackKind::Install,
            |store, stack_id| {
                let mut installed = Vec::new();
                for member in members {
                    let package = store
                        .control
                        .checkpoint()
                        .map_err(anyhow::Error::from)
                        .and_then(|()| plan(&*store, member))
                        .and_then(|proposal| {
                            store.install_locked(
                                &game,
                                &member.archive,
                                &proposal,
                                None,
                                &member.approved_executables,
                                Some(CatalogInstall {
                                    release: &member.release,
                                    replacing: None,
                                }),
                                None,
                                policy,
                                Some(stack_id),
                            )
                        })
                        .with_context(|| {
                            format!("{}: installation stack failed", member.release.reference)
                        })?;
                    installed.push(package);
                }
                store
                    .control
                    .advance(ProgressEvent::Commit {
                        package: members
                            .last()
                            .map(|member| member.release.reference.to_string()),
                    })
                    .context("installation stack cancelled before commit")?;
                Ok(installed)
            },
            |store, stack_id, installed| store.finish_stack(stack_id, Some(installed)),
        )
    }

    pub(super) fn run_stack(
        &mut self,
        game: &Path,
        kind: StackKind,
        install: impl FnOnce(&mut Self, &str) -> Result<Vec<ManagedPackage>>,
        finish: impl FnOnce(&mut Self, &str, &[ManagedPackage]) -> Result<()>,
    ) -> Result<Vec<ManagedPackage>> {
        let id = self.begin_stack(game)?;
        let installed = match install(self, &id) {
            Ok(installed) => installed,
            Err(err) => {
                return Err(match self.rollback_stack(&id, game) {
                    Ok(count) => err.context(kind.rolled_back(count)),
                    Err(rollback) => anyhow!(
                        "{err:#}; {} rollback incomplete: {rollback:#}; run 'modn recover'",
                        kind.label()
                    ),
                });
            }
        };
        finish(self, &id, &installed).context(kind.not_finalized())?;
        Ok(installed)
    }

    pub(super) fn recover_stacks_locked(&mut self) -> Result<usize> {
        let mut statement = self
            .connection
            .prepare("SELECT id, game_path FROM pending_stacks ORDER BY id")?;
        let stacks = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(statement);
        for (id, game) in &stacks {
            self.rollback_stack(id, Path::new(game))?;
        }
        Ok(stacks.len())
    }

    pub(crate) fn begin_stack(&mut self, game: &Path) -> Result<String> {
        let marker = Builder::new()
            .prefix("stack-")
            .tempdir_in(&self.state_root)?;
        let id = marker
            .path()
            .file_name()
            .context("missing stack id")?
            .to_string_lossy()
            .into_owned();
        self.connection.execute(
            "INSERT INTO pending_stacks(id,game_path) VALUES (?1,?2)",
            params![id, game.to_string_lossy().as_ref()],
        )?;
        Ok(id)
    }

    fn finish_stack(&mut self, id: &str, installed: Option<&[ManagedPackage]>) -> Result<()> {
        let _critical = enter_critical_section();
        self.committed_operation = None;
        let record = match (self.history.as_ref(), installed) {
            (Some(context), Some(packages)) => {
                Some(crate::history::stack_operation(context, id, packages))
            }
            _ => None,
        };
        let approvals = self.approvals.take_stack();
        let tx = self.connection.transaction()?;
        if let Some(record) = &record {
            crate::history::insert(&tx, record)?;
        }
        if installed.is_some() {
            for approval in &approvals {
                crate::approval::write_staged(&tx, approval)?;
            }
        }
        close_stack(&tx, id)?;
        tx.commit()?;
        self.committed_operation = record.map(|record| record.id);
        Ok(())
    }

    pub(crate) fn rollback_stack(&mut self, id: &str, game: &Path) -> Result<usize> {
        let _critical = enter_critical_section();
        let context = self.history.take();
        let control = std::mem::take(&mut self.control);
        let result = self.rollback_stack_members(id, game);
        self.control = control;
        self.history = context;
        result
    }

    fn rollback_stack_members(&mut self, id: &str, game: &Path) -> Result<usize> {
        let mut statement = self.connection.prepare(
            "SELECT package_id FROM pending_stack_packages WHERE stack_id=?1 ORDER BY ord DESC",
        )?;
        let members = statement
            .query_map([id], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(statement);
        let mut commit = super::withdrawal::RemovalCommit::default();
        for package_id in &members {
            self.uninstall_locked(game, package_id, &mut commit)
                .with_context(|| format!("cannot roll back stack package {package_id}"))?;
        }
        self.finish_stack(id, None)?;
        Ok(members.len())
    }
}
