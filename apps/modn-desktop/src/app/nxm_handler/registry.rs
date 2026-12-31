use super::{Action, Outcome, Status, held_by_other_modn};
use crate::backend::LaunchProfile;
use anyhow::Result;
use windows_registry::{CURRENT_USER, Key};

const USER_NXM: &str = r"Software\Classes\nxm";
const COMMAND: &str = r"shell\open\command";
const MODN_COMMAND: &str = "ModnCommand";
const PREVIOUS_COMMAND: &str = "ModnPreviousCommand";
const CREATED: &str = "ModnCreated";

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
                && held_by_other_modn(&current, self.launch_profile)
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

fn current_command(key: &Key) -> Option<String> {
    key.open(COMMAND).ok()?.get_string("").ok()
}

fn forget_markers(key: &Key) {
    for name in [MODN_COMMAND, PREVIOUS_COMMAND, CREATED] {
        key.remove_value(name).ok();
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
