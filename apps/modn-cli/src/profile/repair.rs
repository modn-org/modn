use super::mutation::{
    preview_first, print_toggle_changes, resolve_profile, toggle_changes_json, MutationMode,
    Planned, PreOpenGate,
};
use super::{print_json, RepairArgs};
use anyhow::Result;
use modn_core::manager_roots::ManagerRoots;
use modn_core::transactions::PackageRepair;
use serde_json::json;

pub(super) fn run(
    args: &RepairArgs,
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
            let plan = store.plan_package_repair(root, &args.package)?;
            if args.dry_run || plan.changes.is_empty() {
                print_report(&plan, json, args.dry_run)?;
                return Ok(Planned::Finished);
            }
            if !args.yes {
                return Ok(Planned::ApprovalRequired {
                    profile: resolve_profile(store, root, None)?,
                });
            }
            Ok(Planned::Write(()))
        },
        |store, root, ()| {
            let repaired = store.repair_package(root, &args.package, args.expect_changed)?;
            print_report(&repaired, json, false)
        },
    )
}

fn print_report(report: &PackageRepair, json: bool, dry_run: bool) -> Result<()> {
    if json {
        return print_json(&json!({
            "package": report.package,
            "changes": toggle_changes_json(&report.changes),
            "dry_run": dry_run,
        }));
    }
    if report.changes.is_empty() {
        println!(
            "Package {} has each of its files in the game.",
            report.package
        );
        return Ok(());
    }
    let prefix = if dry_run { "Would write" } else { "Wrote" };
    println!(
        "{prefix} {} file(s) of {}:",
        report.changes.len(),
        report.package
    );
    print_toggle_changes(&report.changes);
    Ok(())
}
