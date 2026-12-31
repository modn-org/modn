use crate::backend::{Backend, NXM_HANDLER_FLAGS};
use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::path::Path;

#[cfg(any(target_os = "linux", test))]
mod desktop_entry;
#[cfg(windows)]
mod registry;

#[cfg(target_os = "linux")]
pub(crate) use desktop_entry::Handler;
#[cfg(windows)]
pub(crate) use registry::Handler;

const LINK: &str = if cfg!(windows) { "\"%1\"" } else { "%u" };
const RESERVED: &[char] = &[
    ' ', '\t', '\'', '>', '<', '~', '|', '&', ';', '*', '?', '#', '(', ')',
];
const REFUSED: &[char] = if cfg!(windows) {
    &['"', '%']
} else {
    &['"', '%', '\\', '$', '`', '\n']
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Register,
    Unregister,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Registered,
    AlreadyRegistered,
    Unregistered,
    NotRegistered,
    LeftOtherHandler,
}

impl Outcome {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Registered => "Modn now opens nxm:// links from Nexus Mods.",
            Self::AlreadyRegistered => "Modn already opens nxm:// links with these settings.",
            Self::Unregistered => {
                "Modn no longer opens nxm:// links. The previous handler, if any, is back."
            }
            Self::NotRegistered => "Modn is not the nxm:// handler. Nothing changed.",
            Self::LeftOtherHandler => {
                "Another program now opens nxm:// links. Modn left that handler in place."
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Modn,
    OtherProgram,
    Unset,
}

pub(crate) fn action_in(args: &[OsString]) -> Option<Action> {
    let [register, unregister] = NXM_HANDLER_FLAGS;
    args.iter().find_map(|arg| match arg.to_str() {
        Some(flag) if flag == register => Some(Action::Register),
        Some(flag) if flag == unregister => Some(Action::Unregister),
        _ => None,
    })
}

pub(crate) fn command_line(exe: &Path, backend: &Backend) -> Result<String> {
    if cfg!(target_os = "linux") && exe.to_string_lossy().contains('=') {
        bail!("The nxm handler command cannot start a program from a path with an equals sign");
    }
    let mut parts = vec![quote(exe)?];
    let options = [
        ("--backend", Some(&backend.binary)),
        ("--state-dir", Some(&backend.state)),
        ("--data-dir", backend.data.as_ref()),
        ("--module-dir", backend.modules.as_ref()),
        ("--evidence-dir", backend.evidence.as_ref()),
    ];
    for (flag, value) in options {
        if let Some(value) = value {
            parts.push(flag.to_owned());
            parts.push(quote(value)?);
        }
    }
    parts.push(LINK.to_owned());
    Ok(parts.join(" "))
}

fn quote(path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .context("The nxm handler command needs paths that are valid Unicode")?;
    if text.contains(REFUSED) {
        bail!(
            "The nxm handler command cannot hold a path with a quote, a percent sign or another special character"
        );
    }
    // The generic mode of xdg-open does not remove quotes from an Exec line.
    if cfg!(windows) || text.contains(RESERVED) {
        Ok(format!("\"{text}\""))
    } else {
        Ok(text.to_owned())
    }
}

#[cfg(test)]
#[path = "nxm_handler/command_tests.rs"]
mod tests;
