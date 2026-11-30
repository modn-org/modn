use crate::commands::AdoptArgs;
use crate::modules::content_root_appdata;
use crate::state_access::{InstallationAccess, ManagerState, ProtectedTarget};
use anyhow::{bail, Result};
use modn_core::manager_roots::ManagerRoots;
use modn_core::planning::{self, PlanStatus};
use modn_core::transactions::AdoptionApproval;

pub(super) fn run(
    args: &AdoptArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
) -> Result<()> {
    if !args.dry_run && !(args.acknowledge && args.yes) {
        bail!("adoption records ownership; use --dry-run or both --acknowledge and --yes");
    }
    let selected = ManagerState::load(roots)?
        .for_installation(roots, args.path.clone(), requested)?
        .open(InstallationAccess::ArchivePreview)?;
    let archive = match (&args.archive, &args.catalog) {
        (Some(path), _) => path.clone(),
        (None, Some(target)) => {
            crate::catalog_match::catalog_archive(roots, &selected.game_id, target, json)?
        }
        (None, None) => bail!("name an archive or --catalog <mod>"),
    };
    let appdata = content_root_appdata(roots, &selected.game_id)?;
    let plan = match &appdata {
        Some(appdata) => planning::preview_adoption_with_appdata(
            roots,
            &selected.game_id,
            &selected.root,
            &archive,
            appdata,
        )?,
        None => planning::preview_adoption(roots, &selected.game_id, &selected.root, &archive)?,
    };
    if args.dry_run {
        let status = if plan.status == PlanStatus::Blocked {
            "blocked"
        } else {
            "verification_required"
        };
        let pending = [
            "target byte size and BLAKE3 digest match",
            "staged archive content",
            "ownership and recorded conflicts",
            "current paths and pending transactions",
        ];
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "dry_run": true,
                    "status": status,
                    "target_contents_verified": false,
                    "checks_pending_until_commit": pending,
                    "plan": plan,
                }))?
            );
        } else {
            println!("Adoption preview: {status} (metadata only)");
            println!("Archive BLAKE3: {}", plan.archive_blake3);
            for file in &plan.operations {
                println!(
                    "{} => {} ({} bytes)",
                    file.source, file.destination, file.bytes
                );
            }
            for issue in &plan.blockers {
                println!("BLOCKER {}: {}", issue.code, issue.message);
            }
            println!("Pending until approved commit: {}.", pending.join(", "));
        }
        return Ok(());
    }
    if plan.status == PlanStatus::Blocked {
        bail!(
            "adoption proposal is blocked: {}",
            serde_json::to_string(&plan.blockers)?
        );
    }
    let game_id = selected.game_id;
    let game = selected.root;
    drop(selected.store);
    let mut store = ManagerState::load(roots)?.open_writable(&ProtectedTarget {
        game: Some(game_id.clone()),
        root: Some(game.clone()),
    })?;
    let package = match &appdata {
        Some(appdata) => store.adopt_archive_with_appdata(
            roots,
            &game_id,
            &game,
            &archive,
            &plan.archive_blake3,
            AdoptionApproval::Acknowledged,
            appdata,
        )?,
        None => store.adopt_archive(
            roots,
            &game_id,
            &game,
            &archive,
            &plan.archive_blake3,
            AdoptionApproval::Acknowledged,
        )?,
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&package)?);
    } else {
        println!(
            "Adopted {} ({} individual owned files; game bytes unchanged)",
            package.id,
            package.files.len()
        );
    }
    Ok(())
}
