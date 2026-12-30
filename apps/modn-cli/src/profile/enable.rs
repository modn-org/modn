use super::mutation::{
    preview_first, print_toggle_changes, print_unrestorable, resolve_profile, toggle_changes_json,
    MutationMode, Planned, PreOpenGate,
};
use super::{print_json, EnableArgs};
use anyhow::Result;
use modn_core::manager_roots::ManagerRoots;
use modn_core::transactions::ProfileToggle;
use serde_json::json;

pub(super) fn enable(
    args: &EnableArgs,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
) -> Result<()> {
    run(args, roots, game, json, true)
}

pub(super) fn disable(
    args: &EnableArgs,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
) -> Result<()> {
    run(args, roots, game, json, false)
}

fn run(
    args: &EnableArgs,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
    enabled: bool,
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
            let plan = store.plan_profile_toggle(root, &profile, &args.package, enabled)?;
            if args.dry_run {
                report(&plan, json, true)?;
                return Ok(Planned::Finished);
            }
            if plan.active && !plan.changes.is_empty() && !args.yes {
                return Ok(Planned::ApprovalRequired { profile });
            }
            Ok(Planned::Write(profile))
        },
        |store, root, profile| {
            let result = store.profile_toggle(root, &profile, &args.package, enabled)?;
            report(&result, json, false)
        },
    )
}

fn report(toggle: &ProfileToggle, json: bool, dry_run: bool) -> Result<()> {
    let changes = toggle_changes_json(&toggle.changes);
    if json {
        return print_json(&json!({
            "profile": toggle.profile,
            "package": toggle.package,
            "enabled": toggle.enabled,
            "active": toggle.active,
            "changes": changes,
            "unrestorable": toggle.unrestorable,
            "dry_run": dry_run,
        }));
    }
    let verb = if toggle.enabled {
        "enabled"
    } else {
        "disabled"
    };
    if !toggle.active {
        println!(
            "{} is now {verb} in inactive profile {:?}; game files are unchanged.",
            toggle.package, toggle.profile
        );
        return Ok(());
    }
    if toggle.changes.is_empty() {
        println!(
            "{} is already {verb} in profile {:?}; no files changed.",
            toggle.package, toggle.profile
        );
        return Ok(());
    }
    let prefix = if dry_run { "Would change" } else { "Changed" };
    println!(
        "{prefix} {} file(s) for {} in profile {:?}:",
        toggle.changes.len(),
        toggle.package,
        toggle.profile
    );
    print_toggle_changes(&toggle.changes);
    print_unrestorable(&toggle.unrestorable);
    Ok(())
}
