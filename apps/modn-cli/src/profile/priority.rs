use super::mutation::{
    preview_first, print_toggle_changes, resolve_profile, toggle_changes_json, MutationMode,
    Planned, PreOpenGate,
};
use super::{open_installation, print_json, PriorityArgs};
use crate::state_access::InstallationAccess;
use anyhow::Result;
use modn_core::manager_roots::ManagerRoots;
use modn_core::profiles::Placement;
use modn_core::transactions::PriorityReport;
use serde_json::json;

pub(super) fn run(
    args: &PriorityArgs,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
) -> Result<()> {
    if !args.dry_run && !args.apply {
        return run_rank_only(args, roots, game, json);
    }
    let placement = placement(args);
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
            let planned =
                store.plan_priority(root, &profile, &args.package, &placement, args.dry_run)?;
            if args.dry_run {
                print_report(&planned, json)?;
                return Ok(Planned::Finished);
            }
            if !planned.changes.is_empty() && !args.yes {
                return Ok(Planned::ApprovalRequired { profile });
            }
            Ok(Planned::Write(profile))
        },
        |store, root, profile| {
            let report =
                store.set_priority_applied(root, &profile, &args.package, &placement, true)?;
            print_report(&report, json)
        },
    )
}

fn run_rank_only(
    args: &PriorityArgs,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
) -> Result<()> {
    let selected = open_installation(roots, args.path.clone(), game, InstallationAccess::Write)?;
    let mut store = selected
        .store
        .expect("the selected installation has manager state");
    let profile = resolve_profile(&store, &selected.root, args.profile.as_deref())?;
    let report = store.move_priority(&selected.root, &profile, &args.package, &placement(args))?;
    print_report(&report, json)
}

fn placement(args: &PriorityArgs) -> Placement {
    if let Some(rank) = args.rank {
        return Placement::Rank(i64::from(rank));
    }
    if let Some(after) = &args.after {
        return Placement::After(after.clone());
    }
    Placement::Before(args.before.clone().unwrap_or_default())
}

fn print_report(report: &PriorityReport, json: bool) -> Result<()> {
    let changes = toggle_changes_json(&report.changes);
    if json {
        return print_json(&json!({
            "profile": report.profile,
            "package": report.package,
            "rank": report.rank,
            "applied": report.applied,
            "changes": changes,
            "dry_run": report.dry_run,
        }));
    }
    if report.dry_run {
        println!("Would change {} file(s):", report.changes.len());
        print_toggle_changes(&report.changes);
        println!(
            "{} would move to rank {} in profile {:?}; --dry-run wrote nothing.",
            report.package, report.rank, report.profile
        );
        return Ok(());
    }
    if !report.applied {
        println!(
            "{} is now rank {} in profile {:?}. Game files still follow the previous priority order; run 'modn profile apply --yes' or repeat with --apply.",
            report.package, report.rank, report.profile
        );
        return Ok(());
    }
    if report.changes.is_empty() {
        println!(
            "{} is now rank {} in profile {:?}; game files already follow the new order.",
            report.package, report.rank, report.profile
        );
    } else {
        println!("Changed {} file(s):", report.changes.len());
        print_toggle_changes(&report.changes);
    }
    Ok(())
}
