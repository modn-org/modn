use crate::commands::DeployArgs;
use crate::progress::Progress;
use crate::selection::selected_installation;
use crate::state_access::{ManagerState, ProtectedTarget};
use anyhow::Result;
use modn_core::deploy::{
    plan_deploy, run_deploy, DeployChangeAction, DeployFileChange, DeployPlan, DeployResult,
};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;

pub(super) fn run(
    args: &DeployArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    if requested.is_some_and(|id| id != args.game) {
        return Err(coded(
            ErrorCode::DeployFailed,
            "DEPLOY_FAILED: --game must match the deploy game ID",
        ));
    }
    progress.begin()?;
    let state = ManagerState::load(roots)?;
    let (game_id, installation, plan) = {
        let Some(read) = state.existing() else {
            return Err(coded(
                ErrorCode::DeployFailed,
                format!(
                    "DEPLOY_FAILED: no manager state database; register the installation with \
                     `modn game add {} --path <installation>`",
                    args.game
                ),
            ));
        };
        let (game_id, installation) =
            selected_installation(roots, Some(read), args.path.clone(), Some(&args.game)).map_err(
                |error| coded(ErrorCode::DeployFailed, format!("DEPLOY_FAILED: {error:#}")),
            )?;
        if game_id != args.game {
            return Err(coded(
                ErrorCode::DeployFailed,
                format!(
                    "DEPLOY_FAILED: the selected installation is registered as {game_id}, not {}",
                    args.game
                ),
            ));
        }
        let plan = plan_deploy(roots, Some(read), &game_id, &installation, args.timeout)?;
        (game_id, installation, plan)
    };
    if args.dry_run {
        print_plan(&plan, json)?;
        if !json {
            println!("No game file or manager record changes.");
        }
        return Ok(());
    }
    if progress.enabled() && !args.yes {
        return Err(coded(
            ErrorCode::ApprovalRequired,
            "deploy runs an external tool and writes game outputs; pass --yes with --progress json",
        ));
    }
    if !args.yes {
        print_plan(&plan, json)?;
        return Err(coded(
            ErrorCode::InvalidArguments,
            "deploy runs an external tool and writes game outputs; rerun with --yes",
        ));
    }
    let store = state.open_writable(&ProtectedTarget {
        game: Some(game_id.clone()),
        root: Some(installation.clone()),
    })?;
    let result = run_deploy(
        roots,
        &store,
        &game_id,
        &installation,
        args.timeout,
        progress.control(),
    )?;
    print_result(&plan, &result, json)
}

/// The tool and its separate arguments, as one display line.
fn tool_command(plan: &DeployPlan) -> String {
    if plan.args.is_empty() {
        plan.tool.clone()
    } else {
        format!("{} {}", plan.tool, plan.args.join(" "))
    }
}

fn plan_document(plan: &DeployPlan) -> serde_json::Value {
    serde_json::json!({
        "game_id": plan.game_id,
        "installation": plan.installation,
        "tool": plan.tool,
        "args": plan.args,
        "outputs": plan.outputs,
        "dry_run": true,
        "timeout_seconds": plan.timeout_seconds,
        "existing": plan.existing,
        "changed": [],
    })
}

fn result_document(plan: &DeployPlan, result: &DeployResult) -> serde_json::Value {
    serde_json::json!({
        "game_id": result.game_id,
        "installation": result.installation,
        "tool": plan.tool,
        "args": plan.args,
        "outputs": plan.outputs,
        "dry_run": false,
        "operation_id": result.operation_id,
        "snapshot": {
            "id": result.operation_id,
            "files": result.snapshot_files,
            "bytes": result.snapshot_bytes,
        },
        "exit": result.exit,
        "duration_ms": result.duration_ms,
        "changed": result.changed,
    })
}

fn print_plan(plan: &DeployPlan, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(&plan_document(plan))?);
        return Ok(());
    }
    println!("Deploying {} with {}", plan.game_id, tool_command(plan));
    println!("Outputs: {}", plan.outputs.join(", "));
    for output in &plan.existing {
        println!(
            "  {}: {} files, {} bytes",
            output.path, output.files, output.bytes
        );
    }
    println!("Timeout: {} seconds", plan.timeout_seconds);
    Ok(())
}

fn print_result(plan: &DeployPlan, result: &DeployResult, json: bool) -> Result<()> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&result_document(plan, result))?
        );
        return Ok(());
    }
    println!("Deploying {} with {}", plan.game_id, tool_command(plan));
    println!("Outputs: {}", plan.outputs.join(", "));
    println!(
        "Snapshot: {} files, {} bytes",
        result.snapshot_files, result.snapshot_bytes
    );
    let seconds = result.duration_ms as f64 / 1000.0;
    match result.exit.code {
        Some(code) => println!("Tool exited {code} in {seconds:.1}s"),
        None => println!("Tool ended by a signal in {seconds:.1}s"),
    }
    let counts = change_counts(&result.changed);
    println!(
        "Created {} files, replaced {}, deleted {}",
        counts.created, counts.replaced, counts.deleted
    );
    let stderr = result.stderr.trim_end();
    if !stderr.is_empty() {
        eprintln!("{stderr}");
    }
    Ok(())
}

struct ChangeCounts {
    created: usize,
    replaced: usize,
    deleted: usize,
}

fn change_counts(changes: &[DeployFileChange]) -> ChangeCounts {
    let mut counts = ChangeCounts {
        created: 0,
        replaced: 0,
        deleted: 0,
    };
    for change in changes {
        match change.action {
            DeployChangeAction::Created => counts.created += 1,
            DeployChangeAction::Replaced => counts.replaced += 1,
            DeployChangeAction::Deleted => counts.deleted += 1,
        }
    }
    counts
}
