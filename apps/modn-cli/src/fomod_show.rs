//! `modn fomod show`: describe a FOMOD installer for an option wizard.

use anyhow::Result;
use clap::Subcommand;
use modn_core::fomod::{find_installer_schema, installer_schema, ConditionSchema};
use std::path::PathBuf;

#[derive(Subcommand)]
pub(super) enum FomodCommand {
    /// List the steps, groups and options of an archive's FOMOD installer.
    Show {
        archive: PathBuf,
        /// Print `null` (or a note) for an archive without an installer
        /// instead of failing.
        #[arg(long)]
        if_present: bool,
    },
}

pub(super) fn run(command: &FomodCommand, json: bool) -> Result<()> {
    let FomodCommand::Show {
        archive,
        if_present,
    } = command;
    let schema = if *if_present {
        match find_installer_schema(archive)? {
            Some(schema) => schema,
            None if json => {
                println!("null");
                return Ok(());
            }
            None => {
                println!("The archive has no FOMOD installer.");
                return Ok(());
            }
        }
    } else {
        installer_schema(archive)?
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&schema)?);
        return Ok(());
    }
    println!("Installer: {}", schema.installer);
    for step in &schema.steps {
        match &step.visible {
            Some(condition) => println!("Step {} (when {})", step.name, describe(condition)),
            None => println!("Step {}", step.name),
        }
        for group in &step.groups {
            println!("  Group {} ({})", group.name, group.rule.replace('_', " "));
            for option in &group.options {
                let conditional = if option.type_patterns.is_empty() {
                    ""
                } else {
                    ", conditional"
                };
                println!(
                    "    {} [{}{conditional}]",
                    option.name,
                    option.default_type.replace('_', " ")
                );
            }
        }
    }
    match (&schema.defaults, &schema.defaults_error) {
        (Some(defaults), _) => {
            println!("Defaults:");
            for choice in defaults {
                println!(
                    "  {} / {}: {}",
                    choice.step,
                    choice.group,
                    choice.plugins.join(", ")
                );
            }
        }
        (None, Some(error)) => println!("The defaults cannot install: {error}"),
        (None, None) => {}
    }
    Ok(())
}

fn describe(condition: &ConditionSchema) -> String {
    match condition {
        ConditionSchema::Flag(flag) => format!("{} = {:?}", flag.name, flag.value),
        ConditionSchema::All(all) => join(all, " and "),
        ConditionSchema::Any(any) => join(any, " or "),
        ConditionSchema::Unsupported(kind) => format!("unsupported {kind}"),
        _ => "unknown condition".to_owned(),
    }
}

fn join(conditions: &[ConditionSchema], separator: &str) -> String {
    let parts: Vec<String> = conditions.iter().map(describe).collect();
    if parts.len() == 1 {
        parts.into_iter().next().unwrap_or_default()
    } else {
        format!("({})", parts.join(separator))
    }
}
