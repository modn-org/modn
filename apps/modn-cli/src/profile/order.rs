use super::mutation::{
    preview_first, print_toggle_changes, resolve_profile, toggle_changes_json, MutationMode,
    Planned, PreOpenGate,
};
use super::{print_json, OrderArgs};
use anyhow::Result;
use modn_core::manager_roots::ManagerRoots;
use modn_core::transactions::ProfileApply;
use serde_json::json;

pub(super) fn run(
    args: &OrderArgs,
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
            let profile = resolve_profile(store, root, args.profile.as_deref())?;
            let plan = store.plan_profile_order(root, &profile, &args.packages)?;
            if args.dry_run {
                print_report(&plan, json, true)?;
                return Ok(Planned::Finished);
            }
            if !plan.changes.is_empty() && !args.yes {
                return Ok(Planned::ApprovalRequired { profile });
            }
            Ok(Planned::Write(profile))
        },
        |store, root, profile| {
            let report = store.set_profile_order(root, &profile, &args.packages)?;
            print_report(&report, json, false)
        },
    )
}

fn print_report(report: &ProfileApply, json: bool, dry_run: bool) -> Result<()> {
    if json {
        return print_json(&json!({
            "profile": report.profile,
            "active": report.active,
            "changes": toggle_changes_json(&report.changes),
            "dry_run": dry_run,
        }));
    }
    let count = report.changes.len();
    if dry_run {
        println!("Would change {count} file(s):");
        print_toggle_changes(&report.changes);
        println!("--dry-run wrote nothing.");
        return Ok(());
    }
    println!("Set the priority order of profile {:?}.", report.profile);
    if count > 0 {
        println!("Changed {count} file(s):");
        print_toggle_changes(&report.changes);
    }
    Ok(())
}
