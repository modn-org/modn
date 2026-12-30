use super::open_installation;
use crate::state_access::InstallationAccess;
use anyhow::{Context, Result};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::profiles;
use modn_core::state::Store;
use modn_core::transactions::{ToggleAction, ToggleChange};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(super) fn resolve_profile(
    store: &Store,
    game: &Path,
    requested: Option<&str>,
) -> Result<String> {
    match requested {
        Some(profile) => Ok(profile.to_owned()),
        None => Ok(profiles::list(store, game)?
            .into_iter()
            .find(|profile| profile.active)
            .context("the installation has no active profile")?
            .name),
    }
}

pub(super) struct MutationMode {
    pub(super) dry_run: bool,
    pub(super) yes: bool,
}

pub(super) enum PreOpenGate {
    PreviewFirst,
    RefuseBeforeOpen { message: String },
}

pub(super) enum Planned<P> {
    Finished,
    ApprovalRequired { profile: String },
    Write(P),
}

pub(super) fn preview_first<P>(
    roots: &ManagerRoots,
    path: Option<PathBuf>,
    game: Option<&str>,
    mode: MutationMode,
    pre_open: PreOpenGate,
    plan: impl FnOnce(&Store, &Path) -> Result<Planned<P>>,
    write: impl FnOnce(&mut Store, &Path, P) -> Result<()>,
) -> Result<()> {
    if !mode.dry_run && !mode.yes {
        if let PreOpenGate::RefuseBeforeOpen { message } = pre_open {
            return Err(coded(ErrorCode::ApprovalRequired, message));
        }
    }
    let planned = {
        let selected = open_installation(roots, path.clone(), game, InstallationAccess::Preview)?;
        let store = selected
            .store
            .expect("the selected installation has manager state");
        plan(&store, &selected.root)?
    };
    if mode.dry_run {
        return match planned {
            Planned::Finished | Planned::Write(_) => Ok(()),
            Planned::ApprovalRequired { profile } => Err(approval_required(&profile)),
        };
    }
    match planned {
        Planned::Finished => Ok(()),
        Planned::ApprovalRequired { profile } => Err(approval_required(&profile)),
        Planned::Write(payload) => {
            let mut selected = open_installation(roots, path, game, InstallationAccess::Write)?;
            let store = selected
                .store
                .as_mut()
                .expect("the selected installation has manager state");
            write(store, &selected.root, payload)
        }
    }
}

fn approval_required(profile: &str) -> anyhow::Error {
    coded(
        ErrorCode::ApprovalRequired,
        format!(
            "profile {profile:?} changes game files; rerun with --yes, or --dry-run to preview"
        ),
    )
}

pub(super) fn toggle_changes_json(changes: &[ToggleChange]) -> Vec<Value> {
    changes.iter().map(toggle_change_json).collect()
}

pub(super) fn toggle_change_json(change: &ToggleChange) -> Value {
    change_json(
        change.action,
        &change.path,
        change.from.as_deref(),
        change.to.as_deref(),
    )
}

fn change_json(action: ToggleAction, path: &str, from: Option<&str>, to: Option<&str>) -> Value {
    json!({
        "path": path,
        "action": action.as_str(),
        "from": from,
        "to": to,
    })
}

pub(super) fn print_toggle_changes(changes: &[ToggleChange]) {
    for change in changes {
        println!("{}", format_toggle_change(change));
    }
}

pub(super) fn print_unrestorable(packages: &[String]) {
    if !packages.is_empty() {
        println!(
            "  no archive in the cache, so Modn cannot put the files of these back: {}",
            packages.join(", ")
        );
    }
}

pub(super) fn format_toggle_change(change: &ToggleChange) -> String {
    format_change(
        change.action,
        &change.path,
        change.from.as_deref(),
        change.to.as_deref(),
    )
}

fn format_change(action: ToggleAction, path: &str, from: Option<&str>, to: Option<&str>) -> String {
    match action {
        ToggleAction::Remove => match from {
            Some(from) => format!("  remove {path} (was {from})"),
            None => format!("  remove {path}"),
        },
        ToggleAction::Restore | ToggleAction::Replace => match (from, to) {
            (Some(from), Some(to)) => {
                format!("  {} {path} with {to} (was {from})", action.as_str())
            }
            _ => format!("  {} {path}", action.as_str()),
        },
        ToggleAction::Create => match to {
            Some(to) => format!("  create {path} with {to}"),
            None => format!("  create {path}"),
        },
        _ => format!("  {} {path}", action.as_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_change_json_maps_every_action() {
        for (action, name) in [
            (ToggleAction::Remove, "remove"),
            (ToggleAction::Restore, "restore"),
            (ToggleAction::Replace, "replace"),
            (ToggleAction::Create, "create"),
        ] {
            let value = change_json(action, "archive/pc/mod/a.archive", Some("old"), Some("new"));
            assert_eq!(
                value,
                json!({
                    "path": "archive/pc/mod/a.archive",
                    "action": name,
                    "from": "old",
                    "to": "new",
                })
            );
        }
        let created = change_json(ToggleAction::Create, "a/b", None, Some("new"));
        assert_eq!(
            created,
            json!({"path": "a/b", "action": "create", "from": null, "to": "new"})
        );
    }

    #[test]
    fn toggle_change_text_formats_every_action() {
        assert_eq!(
            format_change(ToggleAction::Remove, "a/b", Some("old"), None),
            "  remove a/b (was old)"
        );
        assert_eq!(
            format_change(ToggleAction::Remove, "a/b", None, None),
            "  remove a/b"
        );
        assert_eq!(
            format_change(ToggleAction::Restore, "a/b", Some("second"), Some("first")),
            "  restore a/b with first (was second)"
        );
        assert_eq!(
            format_change(ToggleAction::Restore, "a/b", None, None),
            "  restore a/b"
        );
        assert_eq!(
            format_change(ToggleAction::Replace, "a/b", Some("second"), Some("first")),
            "  replace a/b with first (was second)"
        );
        assert_eq!(
            format_change(ToggleAction::Replace, "a/b", Some("second"), None),
            "  replace a/b"
        );
        assert_eq!(
            format_change(ToggleAction::Create, "a/b", None, Some("new")),
            "  create a/b with new"
        );
        assert_eq!(
            format_change(ToggleAction::Create, "a/b", None, None),
            "  create a/b"
        );
    }
}
