use crate::commands::ModuleCommand;
use anyhow::{bail, Context, Result};
use modn_core::buckets::{local_bucket_module_refusal, BucketStore, ModuleSourceTrustReason};
use modn_core::game_modules::{ModuleRegistry, ModuleSource, ReleaseOutcome};
use modn_core::manager_roots::ManagerRoots;
use serde_json::{json, Value};

pub(super) fn run(command: ModuleCommand, roots: &ManagerRoots, json_output: bool) -> Result<()> {
    crate::state_access::validate_write_targets(roots, None)?;
    let registry = ModuleRegistry::new(roots);
    match command {
        ModuleCommand::Pin { game } => {
            let pin = registry.pin(&game)?;
            if json_output {
                print_json(&json!({
                    "game_id": game,
                    "pinned": {
                        "bucket": pin.bucket,
                        "version": pin.version,
                        "blake3": pin.blake3,
                    },
                }))?;
            } else {
                println!(
                    "Pinned game module {game} at version {}; automatic updates and rollback will not move it.",
                    pin.version
                );
            }
        }
        ModuleCommand::Unpin { game } => {
            registry.unpin(&game)?;
            if json_output {
                print_json(&json!({"game_id": game, "pinned": null}))?;
            } else {
                println!("Unpinned game module {game}; updates and rollback may move it again.");
            }
        }
        ModuleCommand::Update { game } => update(&registry, roots, &game, json_output)?,
        ModuleCommand::Rollback { game, to } => {
            rollback(&registry, &game, to.as_deref(), json_output)?;
        }
        ModuleCommand::Register { .. }
        | ModuleCommand::List
        | ModuleCommand::Remove { .. }
        | ModuleCommand::Check { .. }
        | ModuleCommand::Discover => {
            unreachable!("only release commands reach module_releases::run")
        }
    }
    Ok(())
}

fn update(
    registry: &ModuleRegistry,
    roots: &ManagerRoots,
    game: &str,
    json_output: bool,
) -> Result<()> {
    let active = registry
        .active(game)?
        .with_context(|| format!("no registered game module for {game}"))?;
    let from = active.module.version.clone();
    let Some(bucket) = active.source.bucket.clone() else {
        bail!(
            "game module {game} was registered from a local source; register the new version with `modn module register <directory> --trust`"
        );
    };
    let store = BucketStore::new(roots);
    let decision = store.module_source_trust(&active.source)?;
    if !decision.is_trusted() {
        if matches!(
            decision.reason(),
            ModuleSourceTrustReason::LocalFolderBucket { .. }
        ) {
            bail!("{}", local_bucket_module_refusal(&bucket));
        }
        let reason = decision.reason();
        let remedy = decision
            .remedy_text(game)
            .expect("a refused module source always names a remedy");
        bail!(
            "game module {game} comes from bucket {bucket}, which is not a trusted module source: {reason}. {remedy}"
        );
    }
    let pinned = registry.pin_status(game)?.is_some();
    let modules = if store.zip_revision(&bucket)?.is_some() {
        crate::buckets::sync_zip_catalog(&store, roots, &bucket, None, None, json_output)?.modules
    } else if store.git_revision(&bucket)?.is_some() {
        crate::buckets::sync_catalog(&store, roots, &bucket, None, None, json_output)?.modules
    } else {
        bail!(
            "bucket {bucket} is neither a Git nor a ZIP catalog; cannot update game module {game}"
        );
    };
    let report = modules
        .imported
        .iter()
        .find(|report| report.game_id == game);
    let to = registry
        .active(game)?
        .map(|release| release.module.version)
        .unwrap_or_else(|| from.clone());
    let outcome = if pinned {
        ReleaseOutcome::Pinned
    } else {
        report.map_or(ReleaseOutcome::Unchanged, |report| report.outcome)
    };
    if json_output {
        print_json(&json!({
            "game_id": game,
            "from": from,
            "to": to,
            "outcome": outcome,
        }))?;
    } else if outcome == ReleaseOutcome::Pinned {
        println!(
            "Game module {game} is pinned at {from}; run `modn module unpin {game}` to allow updates."
        );
    } else {
        println!(
            "Game module {game}: {from} -> {to} ({}).",
            outcome_name(outcome)
        );
    }
    Ok(())
}

fn rollback(
    registry: &ModuleRegistry,
    game: &str,
    to: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let active = registry
        .active(game)?
        .with_context(|| format!("no registered game module for {game}"))?;
    let from = active.module.version;
    if let Some(pin) = registry.pin_status(game)? {
        bail!(
            "game module {game} is pinned at {}; run `modn module unpin {game}` before rollback",
            pin.version
        );
    }
    let target = registry.rollback(game, to)?;
    let to = target.module.version;
    if json_output {
        print_json(&json!({"game_id": game, "from": from, "to": to}))?;
    } else {
        println!(
            "Rolled back game module {game} from {from} to {to}; no installed files or game files changed."
        );
    }
    Ok(())
}

pub(super) fn list(roots: &ManagerRoots, json_output: bool) -> Result<()> {
    let registry = ModuleRegistry::new(roots);
    let store = BucketStore::new(roots);
    let mut entries = Vec::new();
    let mut lines = Vec::new();
    for active in registry.list()? {
        let game = active.module.game_id;
        let pin = registry.pin_status(&game)?;
        for release in registry.releases(&game)? {
            let decision = store.module_source_trust(&release.source)?;
            let source_trusted = decision.is_trusted();
            let pinned = pin.as_ref().is_some_and(|pin| {
                pin.version == release.module.version && pin.blake3 == release.blake3
            });
            if json_output {
                entries.push(json!({
                    "module": release.module,
                    "blake3": release.blake3,
                    "source": release.source,
                    "active": release.active,
                    "source_trusted": source_trusted,
                    "pinned": pinned,
                }));
                continue;
            }
            let mut markers = Vec::new();
            if release.active {
                markers.push("active");
            }
            if pinned {
                markers.push("pinned");
            }
            let suffix = if markers.is_empty() {
                String::new()
            } else {
                format!(" [{}]", markers.join(", "))
            };
            lines.push(format!(
                "Game module {game} v{} (host API {}){suffix} {}",
                release.module.version,
                release.module.api_version,
                describe_source(&release.source)
            ));
            lines.push(format!("BLAKE3: {}", release.blake3));
            if !source_trusted {
                if let Some(bucket) = release.source.bucket.as_deref() {
                    let reason = decision.reason();
                    let remedy = decision
                        .remedy_text(&game)
                        .expect("a refused module source always names a remedy");
                    lines.push(format!(
                        "warning: bucket {bucket} is not a trusted module source: {reason}. This release is refused at use. {remedy}"
                    ));
                }
            }
        }
    }
    if json_output {
        print_json(&Value::Array(entries))?;
    } else {
        for line in lines {
            println!("{line}");
        }
    }
    Ok(())
}

fn describe_source(source: &ModuleSource) -> String {
    match source.bucket.as_deref() {
        Some(bucket) => match source.signer_key_id.as_deref() {
            Some(signer) => format!("from bucket {bucket} (signer {signer})"),
            None => format!("from bucket {bucket}"),
        },
        None => "from local registration".to_owned(),
    }
}

fn outcome_name(outcome: ReleaseOutcome) -> &'static str {
    match outcome {
        ReleaseOutcome::Imported => "imported",
        ReleaseOutcome::Unchanged => "unchanged",
        ReleaseOutcome::NotNewer => "not_newer",
        ReleaseOutcome::Pinned => "pinned",
    }
}

fn print_json(value: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}
