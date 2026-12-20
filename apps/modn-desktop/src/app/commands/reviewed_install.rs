use super::args;
use super::fomod::SelectionsFile;
use super::{Approvals, ensure_not_cancelled, run_blocking, run_write};
use crate::app::error::CommandError;
use crate::app::nxm_links::NxmLinks;
use crate::app::state::{AppState, RunGuard};
use crate::backend::{Backend, Game, PlanDocument, Review};
use serde_json::Value;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) enum Target {
    Archive {
        source: PathBuf,
    },
    LocalFomod {
        archive: PathBuf,
        selections: SelectionsFile,
    },
    NxmDirect {
        handle: String,
        link: String,
        displayed: Option<String>,
    },
    NxmFomod {
        handle: String,
        link: String,
        selections: SelectionsFile,
    },
}

trait Runner {
    fn review_archive(
        &mut self,
        game: &Game,
        source: &Path,
    ) -> impl Future<Output = Result<Review, CommandError>> + Send;

    fn preview(
        &mut self,
        args: Vec<OsString>,
    ) -> impl Future<Output = Result<PlanDocument, CommandError>> + Send;

    fn check_cancelled(&mut self) -> Result<(), CommandError>;

    fn write(
        &mut self,
        args: Vec<OsString>,
    ) -> impl Future<Output = Result<Value, CommandError>> + Send;
}

pub(super) async fn execute(
    app: tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    target: Target,
    approvals: Approvals,
) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let mut runner = TauriRunner {
        app,
        state,
        backend,
        run: Some(run),
    };
    run_pipeline(&mut runner, &state.nxm, &game, target, approvals).await
}

struct TauriRunner<'a> {
    app: tauri::AppHandle,
    state: &'a AppState,
    backend: Backend,
    run: Option<RunGuard>,
}

impl Runner for TauriRunner<'_> {
    fn review_archive(
        &mut self,
        game: &Game,
        source: &Path,
    ) -> impl Future<Output = Result<Review, CommandError>> + Send {
        let backend = self.backend.clone();
        let busy = Arc::clone(&self.state.busy);
        let game = game.clone();
        let source = source.to_path_buf();
        async move { run_blocking(&busy, move || backend.review(&game, &source)).await }
    }

    fn preview(
        &mut self,
        args: Vec<OsString>,
    ) -> impl Future<Output = Result<PlanDocument, CommandError>> + Send {
        let backend = self.backend.clone();
        let busy = Arc::clone(&self.state.busy);
        async move { run_blocking(&busy, move || PlanDocument::decode(backend.call(&args)?)).await }
    }

    fn check_cancelled(&mut self) -> Result<(), CommandError> {
        match &self.run {
            Some(run) => ensure_not_cancelled(run),
            None => Err(CommandError::backend_failed()),
        }
    }

    fn write(
        &mut self,
        args: Vec<OsString>,
    ) -> impl Future<Output = Result<Value, CommandError>> + Send {
        let app = self.app.clone();
        let state = self.state;
        let run = self.run.take();
        async move {
            let run = run.ok_or_else(CommandError::backend_failed)?;
            run_write(&app, state, run, args).await
        }
    }
}

enum Prepared {
    Archive {
        source: PathBuf,
        review: Review,
    },
    LocalFomod {
        archive: PathBuf,
        selections: SelectionsFile,
    },
    NxmDirect {
        handle: String,
        link: String,
    },
    NxmFomod {
        handle: String,
        link: String,
        selections: SelectionsFile,
    },
}

impl Prepared {
    fn dry_run_args(
        &self,
        game: &Game,
        allow_native_injector: bool,
        executables: &[String],
    ) -> Result<Vec<OsString>, CommandError> {
        match self {
            Self::Archive { review, .. } => args::install_archive_dry_run(
                game,
                &review.archive,
                allow_native_injector,
                executables,
            ),
            Self::LocalFomod {
                archive,
                selections,
            } => Ok(args::fomod_archive_dry_run(
                game,
                archive,
                selections.path(),
                allow_native_injector,
            )),
            Self::NxmDirect { link, .. } => {
                args::nxm_direct_dry_run(game, link, allow_native_injector, executables)
            }
            Self::NxmFomod {
                link, selections, ..
            } => Ok(args::fomod_nxm_direct_dry_run(
                game,
                link,
                selections.path(),
                allow_native_injector,
            )),
        }
    }

    fn commit_args(
        &self,
        game: &Game,
        allow_native_injector: bool,
        executables: &[String],
        review_identity: &str,
    ) -> Result<Vec<OsString>, CommandError> {
        match self {
            Self::Archive { review, .. } => args::install_archive_commit(
                game,
                &review.archive,
                allow_native_injector,
                executables,
                review_identity,
            ),
            Self::LocalFomod {
                archive,
                selections,
            } => Ok(args::fomod_archive_commit(
                game,
                archive,
                selections.path(),
                allow_native_injector,
                review_identity,
            )),
            Self::NxmDirect { link, .. } => args::nxm_direct_commit(
                game,
                link,
                allow_native_injector,
                executables,
                review_identity,
            ),
            Self::NxmFomod {
                link, selections, ..
            } => Ok(args::fomod_nxm_direct_commit(
                game,
                link,
                selections.path(),
                allow_native_injector,
                review_identity,
            )),
        }
    }

    fn is_fomod(&self) -> bool {
        matches!(self, Self::LocalFomod { .. } | Self::NxmFomod { .. })
    }

    fn handle(&self) -> Option<&str> {
        match self {
            Self::NxmDirect { handle, .. } | Self::NxmFomod { handle, .. } => Some(handle),
            Self::Archive { .. } | Self::LocalFomod { .. } => None,
        }
    }
}

async fn run_pipeline<R: Runner>(
    runner: &mut R,
    nxm: &NxmLinks,
    game: &Game,
    target: Target,
    approvals: Approvals,
) -> Result<Value, CommandError> {
    if matches!(target, Target::LocalFomod { .. } | Target::NxmFomod { .. })
        && !approvals.allow_executables.is_empty()
    {
        return Err(CommandError::PlanBlocked);
    }
    let (plan, prepared) = preview_target(runner, game, target, &approvals).await?;
    if !plan.reviewable() {
        if !prepared.is_fomod()
            && let Some(candidates) = executable_approval(&plan, &approvals.allow_executables)
        {
            let mut vetted = approvals.allow_executables.clone();
            vetted.extend(candidates.iter().cloned());
            let args = prepared.dry_run_args(game, approvals.allow_native_injector, &vetted)?;
            let vetted_plan = runner.preview(args).await?;
            runner.check_cancelled()?;
            if vetted_plan.reviewable() {
                return Err(CommandError::approval_required(false, candidates));
            }
        }
        return Err(CommandError::PlanBlocked);
    }
    let commit = prepared.commit_args(
        game,
        approvals.allow_native_injector,
        &approvals.allow_executables,
        &plan.review_identity,
    )?;
    fresh_check(runner, game, &prepared, &plan, &approvals).await?;
    runner.check_cancelled()?;
    let result = runner.write(commit).await;
    if result.is_ok()
        && let Some(handle) = prepared.handle()
    {
        nxm.remove(handle);
    }
    result
}

async fn preview_target<R: Runner>(
    runner: &mut R,
    game: &Game,
    target: Target,
    approvals: &Approvals,
) -> Result<(PlanDocument, Prepared), CommandError> {
    let approved = approvals.allow_native_injector || !approvals.allow_executables.is_empty();
    let (plan, prepared) = match target {
        Target::Archive { source } => {
            let review = runner.review_archive(game, &source).await?;
            runner.check_cancelled()?;
            let plan = if approved {
                let args = args::install_archive_dry_run(
                    game,
                    &review.archive,
                    approvals.allow_native_injector,
                    &approvals.allow_executables,
                )?;
                runner.preview(args).await?
            } else {
                review.plan.clone()
            };
            (plan, Prepared::Archive { source, review })
        }
        Target::NxmDirect {
            handle,
            link,
            displayed,
        } => {
            let base_args = args::nxm_direct_dry_run(game, &link, false, &[])?;
            let base = runner.preview(base_args).await?;
            runner.check_cancelled()?;
            if displayed.as_deref() != Some(base.review_identity.as_str()) {
                return Err(CommandError::PlanStale);
            }
            let plan = if approved {
                let args = args::nxm_direct_dry_run(
                    game,
                    &link,
                    approvals.allow_native_injector,
                    &approvals.allow_executables,
                )?;
                runner.preview(args).await?
            } else {
                base
            };
            (plan, Prepared::NxmDirect { handle, link })
        }
        Target::NxmFomod {
            handle,
            link,
            selections,
        } => {
            let args = args::fomod_nxm_direct_dry_run(
                game,
                &link,
                selections.path(),
                approvals.allow_native_injector,
            );
            let plan = runner.preview(args).await?;
            (
                plan,
                Prepared::NxmFomod {
                    handle,
                    link,
                    selections,
                },
            )
        }
        Target::LocalFomod {
            archive,
            selections,
        } => {
            let args = args::fomod_archive_dry_run(
                game,
                &archive,
                selections.path(),
                approvals.allow_native_injector,
            );
            let plan = runner.preview(args).await?;
            (
                plan,
                Prepared::LocalFomod {
                    archive,
                    selections,
                },
            )
        }
    };
    runner.check_cancelled()?;
    Ok((plan, prepared))
}

async fn fresh_check<R: Runner>(
    runner: &mut R,
    game: &Game,
    prepared: &Prepared,
    plan: &PlanDocument,
    approvals: &Approvals,
) -> Result<(), CommandError> {
    match prepared {
        Prepared::Archive { source, review } => {
            let fresh_review = runner.review_archive(game, source).await?;
            runner.check_cancelled()?;
            ensure_review_unchanged(&review.plan, &fresh_review.plan)?;
            if !plan.same_review(&review.plan) {
                let fresh_plan = fresh_dry_run(runner, game, prepared, approvals).await?;
                runner.check_cancelled()?;
                ensure_plan_unchanged(plan, &fresh_plan)?;
            }
            Ok(())
        }
        Prepared::NxmDirect { .. } | Prepared::NxmFomod { .. } => {
            let fresh = fresh_dry_run(runner, game, prepared, approvals).await?;
            runner.check_cancelled()?;
            ensure_plan_unchanged(plan, &fresh)
        }
        Prepared::LocalFomod { .. } => {
            let fresh = fresh_dry_run(runner, game, prepared, approvals).await?;
            runner.check_cancelled()?;
            ensure_review_unchanged(plan, &fresh)
        }
    }
}

async fn fresh_dry_run<R: Runner>(
    runner: &mut R,
    game: &Game,
    prepared: &Prepared,
    approvals: &Approvals,
) -> Result<PlanDocument, CommandError> {
    let args = prepared.dry_run_args(
        game,
        approvals.allow_native_injector,
        &approvals.allow_executables,
    )?;
    runner.preview(args).await
}

pub(super) fn executable_approval(plan: &PlanDocument, approved: &[String]) -> Option<Vec<String>> {
    let mut candidates = BTreeSet::new();
    for blocker in &plan.blockers {
        match blocker.code.as_str() {
            "EXECUTABLE_PAYLOAD" => {}
            "NO_INSTALLABLE_FILES" => continue,
            _ => return None,
        }
        let path = blocker.executable.as_deref()?;
        if !args::game_relative(path) || approved.iter().any(|approved| approved == path) {
            return None;
        }
        candidates.insert(path.to_string());
    }
    if candidates.is_empty() {
        return None;
    }
    Some(candidates.into_iter().collect())
}

pub(super) fn ensure_review_unchanged(
    reviewed: &PlanDocument,
    fresh: &PlanDocument,
) -> Result<(), CommandError> {
    if reviewed.archive_blake3.is_empty() || reviewed.archive_blake3 != fresh.archive_blake3 {
        return Err(CommandError::digest_mismatch());
    }
    ensure_plan_unchanged(reviewed, fresh)
}

pub(super) fn ensure_plan_unchanged(
    plan: &PlanDocument,
    fresh: &PlanDocument,
) -> Result<(), CommandError> {
    if !plan.same_review(fresh) {
        return Err(CommandError::plan_changed());
    }
    Ok(())
}

#[cfg(test)]
#[path = "reviewed_install_tests.rs"]
mod tests;
