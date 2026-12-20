mod game;
mod standalone;
mod validate;
mod write;

pub(crate) use game::{
    conflicts, doctor, list_packages, preview_catalog_install, preview_install,
    preview_profile_switch, preview_undo, preview_uninstall, profile_list, scan,
};
pub(crate) use standalone::{
    catalog_search, history, inspect_archive, list_buckets, registered_games,
};
pub(crate) use write::{
    install_archive, install_catalog, switch_profile, undo_operation, uninstall_package,
};

use super::{find, ToolAccess};
use crate::config::Config;
use anyhow::{bail, Result};
use serde_json::Value;
use std::ffi::OsString;

pub fn arguments(config: &Config, name: &str, input: Value) -> Result<Vec<OsString>> {
    if !input.is_object() {
        bail!("tool arguments must be an object");
    }
    let Some(spec) = find(name) else {
        if input.get("approved").is_some() {
            bail!("preview does not accept approval");
        }
        bail!("unknown tool");
    };
    match spec.access {
        ToolAccess::ReadOnly => {
            if input.get("approved").is_some() {
                bail!("preview does not accept approval");
            }
            (spec.arguments)(config, input)
        }
        ToolAccess::Write => {
            if !config.allow_writes || input.get("approved") != Some(&Value::Bool(true)) {
                bail!("write requires server opt-in and approved=true");
            }
            (spec.arguments)(config, input)
        }
    }
}
