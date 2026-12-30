use crate::backend::{Backend, DEV_FLAG, LaunchProfile, NXM_HANDLER_FLAGS};
use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::path::Path;
use windows_registry::{CURRENT_USER, Key};

const USER_NXM: &str = r"Software\Classes\nxm";
const COMMAND: &str = r"shell\open\command";
const MODN_COMMAND: &str = "ModnCommand";
const PREVIOUS_COMMAND: &str = "ModnPreviousCommand";
const CREATED: &str = "ModnCreated";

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
    HeldByOtherModn,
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
            Self::HeldByOtherModn => {
                "Another Modn on this computer opens nxm:// links. Change the setting there. Nothing changed here."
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

pub(crate) fn command_line(
    exe: &Path,
    backend: &Backend,
    launch_profile: LaunchProfile,
) -> Result<String> {
    let mut parts = vec![quote(exe)?];
    if launch_profile.is_dev() {
        parts.push(DEV_FLAG.to_owned());
    }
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
    parts.push("\"%1\"".to_owned());
    Ok(parts.join(" "))
}

fn quote(path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .context("The nxm handler command needs paths that are valid Unicode")?;
    if text.contains('"') || text.contains('%') {
        bail!("The nxm handler command cannot hold a path with a quote or a percent sign");
    }
    Ok(format!("\"{text}\""))
}

pub(crate) struct Handler<'a> {
    root: &'a Key,
    path: String,
    launch_profile: LaunchProfile,
}

impl Handler<'static> {
    pub(crate) fn current_user(launch_profile: LaunchProfile) -> Self {
        Self {
            root: CURRENT_USER,
            path: USER_NXM.to_owned(),
            launch_profile,
        }
    }
}

impl<'a> Handler<'a> {
    #[cfg(test)]
    pub(crate) fn at(root: &'a Key, path: String, launch_profile: LaunchProfile) -> Self {
        Self {
            root,
            path,
            launch_profile,
        }
    }

    fn held_by_other_modn(&self, key: &Key) -> bool {
        current_command(key).is_some_and(|current| {
            key.get_string(MODN_COMMAND).ok().as_deref() == Some(current.as_str())
                && profile_of(&current) != self.launch_profile
                && program_and_options(&current)
                    .is_some_and(|(program, _)| Path::new(program).exists())
        })
    }

    pub(crate) fn status(&self) -> Status {
        let Ok(key) = self.root.open(&self.path) else {
            return Status::Unset;
        };
        let Some(current) = current_command(&key) else {
            return Status::Unset;
        };
        if key.get_string(MODN_COMMAND).ok().as_deref() == Some(current.as_str())
            && !self.held_by_other_modn(&key)
        {
            Status::Modn
        } else {
            Status::OtherProgram
        }
    }

    pub(crate) fn apply(&self, action: Action, command: &str) -> Result<Outcome> {
        if let Ok(key) = self.root.open(&self.path)
            && self.held_by_other_modn(&key)
        {
            return Ok(Outcome::HeldByOtherModn);
        }
        match action {
            Action::Register => self.register(command),
            Action::Unregister => self.unregister(),
        }
    }

    fn register(&self, command: &str) -> Result<Outcome> {
        let existing = self.root.open(&self.path).ok();
        let key = self.root.create(&self.path)?;
        let current = current_command(&key);
        if current.as_deref() == Some(command) {
            return Ok(Outcome::AlreadyRegistered);
        }
        let owned = key.get_string(MODN_COMMAND).ok();
        let ours = owned.is_some() && owned == current;
        if !ours {
            key.remove_value(PREVIOUS_COMMAND).ok();
            key.remove_value(CREATED).ok();
            match (&existing, &current) {
                (None, _) => key.set_u32(CREATED, 1)?,
                (Some(_), Some(previous)) => key.set_string(PREVIOUS_COMMAND, previous)?,
                (Some(_), None) => {}
            }
        }
        if existing.is_none() {
            key.set_string("", "URL:NXM Protocol")?;
        }
        if key.get_string("URL Protocol").is_err() {
            key.set_string("URL Protocol", "")?;
        }
        key.create(COMMAND)?.set_string("", command)?;
        key.set_string(MODN_COMMAND, command)?;
        Ok(Outcome::Registered)
    }

    fn unregister(&self) -> Result<Outcome> {
        let Ok(key) = self.root.options().read().write().open(&self.path) else {
            return Ok(Outcome::NotRegistered);
        };
        let Ok(owned) = key.get_string(MODN_COMMAND) else {
            return Ok(Outcome::NotRegistered);
        };
        if current_command(&key).as_deref() != Some(owned.as_str()) {
            forget_markers(&key);
            return Ok(Outcome::LeftOtherHandler);
        }
        if key.get_u32(CREATED).is_ok() {
            drop(key);
            self.root.remove_tree(&self.path)?;
            return Ok(Outcome::Unregistered);
        }
        let command = key.create(COMMAND)?;
        match key.get_string(PREVIOUS_COMMAND) {
            Ok(previous) => command.set_string("", previous)?,
            Err(_) => command.remove_value("")?,
        }
        forget_markers(&key);
        Ok(Outcome::Unregistered)
    }
}

fn program_and_options(command: &str) -> Option<(&str, &str)> {
    command.strip_prefix('"')?.split_once("\" ")
}

fn profile_of(command: &str) -> LaunchProfile {
    let options = program_and_options(command).map_or("", |(_, options)| options);
    if options.split(' ').next() == Some(DEV_FLAG) {
        LaunchProfile::Dev
    } else {
        LaunchProfile::Standard
    }
}

fn current_command(key: &Key) -> Option<String> {
    key.open(COMMAND).ok()?.get_string("").ok()
}

fn forget_markers(key: &Key) {
    for name in [MODN_COMMAND, PREVIOUS_COMMAND, CREATED] {
        key.remove_value(name).ok();
    }
}

#[cfg(test)]
#[path = "nxm_handler_tests.rs"]
mod tests;
