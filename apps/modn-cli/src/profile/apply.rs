use super::mutation::{
    preview_first, print_toggle_changes, toggle_changes_json, MutationMode, Planned, PreOpenGate,
};
use super::{print_json, ApplyArgs};
use anyhow::Result;
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::transactions::ProfileApply;
use serde_json::json;

pub(super) fn run(
    args: &ApplyArgs,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
) -> Result<()> {
    preview_first(
        roots,
        args.path.clone(),
        game,
        MutationMode {
            dry_run: args.dry_run,
            yes: args.yes,
        },
        PreOpenGate::PreviewFirst,
        |store, root| {
            let plan = store.plan_profile_apply(root, args.profile.as_deref())?;
            if !plan.active {
                return Err(coded(
                    ErrorCode::ProfileFailed,
                    format!(
                        "PROFILE_FAILED: profile {:?} is not active; switch to it before applying",
                        plan.profile
                    ),
                ));
            }
            if args.dry_run {
                print_report(&plan, json, true)?;
                return Ok(Planned::Finished);
            }
            if !plan.changes.is_empty() && !args.yes {
                return Ok(Planned::ApprovalRequired {
                    profile: plan.profile,
                });
            }
            if plan.changes.is_empty() {
                print_report(&plan, json, false)?;
                return Ok(Planned::Finished);
            }
            Ok(Planned::Write(()))
        },
        |store, root, ()| {
            let applied = store.apply_profile(root, args.profile.as_deref())?;
            print_report(&applied, json, false)
        },
    )
}

fn print_report(report: &ProfileApply, json: bool, dry_run: bool) -> Result<()> {
    let changes = toggle_changes_json(&report.changes);
    if json {
        return print_json(&json!({
            "profile": report.profile,
            "changes": changes,
            "dry_run": dry_run,
        }));
    }
    if report.changes.is_empty() {
        println!(
            "Profile {:?} is already consistent with the game files.",
            report.profile
        );
        return Ok(());
    }
    let prefix = if dry_run { "Would change" } else { "Changed" };
    println!("{prefix} {} file(s):", report.changes.len());
    print_toggle_changes(&report.changes);
    Ok(())
}
