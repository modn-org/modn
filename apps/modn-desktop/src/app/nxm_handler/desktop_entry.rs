use super::{Action, Outcome, Status, held_by_other_modn};
use crate::backend::LaunchProfile;
use anyhow::{Context, Result, bail};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const ENTRY: &str = "org.modn.desktop.nxm.desktop";
const SECTION: &str = "[Default Applications]";
const SCHEME: &str = "x-scheme-handler/nxm";

pub(crate) struct Handler {
    entry: PathBuf,
    defaults: PathBuf,
    launch_profile: LaunchProfile,
}

impl Handler {
    #[cfg(target_os = "linux")]
    pub(crate) fn current_user(launch_profile: LaunchProfile) -> Self {
        let folder = |name: &str, fallback: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(fallback)))
                .filter(|path| path.is_absolute())
                .unwrap_or_default()
        };
        Self::at(
            &folder("XDG_DATA_HOME", ".local/share"),
            &folder("XDG_CONFIG_HOME", ".config"),
            launch_profile,
        )
    }

    pub(crate) fn at(data: &Path, config: &Path, launch_profile: LaunchProfile) -> Self {
        Self {
            entry: data.join("applications").join(ENTRY),
            defaults: config.join("mimeapps.list"),
            launch_profile,
        }
    }

    fn held_by_other_modn(&self) -> bool {
        let entry = text_of(&self.entry).ok().flatten().unwrap_or_default();
        entry
            .lines()
            .find_map(|line| line.strip_prefix("Exec="))
            .is_some_and(|command| held_by_other_modn(command, self.launch_profile))
    }

    pub(crate) fn status(&self) -> Status {
        let text = text_of(&self.defaults).ok().flatten().unwrap_or_default();
        if !self.entry.is_file() && handlers_in(&text).any(is_ours) {
            return Status::OtherProgram;
        }
        match owner_in(&text) {
            Status::Modn if self.held_by_other_modn() => Status::OtherProgram,
            owner => owner,
        }
    }

    pub(crate) fn apply(&self, action: Action, command: &str) -> Result<Outcome> {
        if self.entry.is_relative() || self.defaults.is_relative() {
            bail!("HOME is not set to an absolute folder");
        }
        let defaults = text_of(&self.defaults)?.unwrap_or_default();
        if owner_in(&defaults) == Status::Modn && self.held_by_other_modn() {
            return Ok(Outcome::HeldByOtherModn);
        }
        match action {
            Action::Register => self.register(command),
            Action::Unregister => self.unregister(),
        }
    }

    fn register(&self, command: &str) -> Result<Outcome> {
        let defaults = text_of(&self.defaults)?;
        let stored = text_of(&self.entry)?;
        let entry = entry_text(command);
        let owner = owner_in(defaults.as_deref().unwrap_or_default());
        if owner == Status::Modn && stored.as_ref() == Some(&entry) {
            return Ok(Outcome::AlreadyRegistered);
        }
        replace(&self.entry, stored.as_deref(), &entry)?;
        if owner != Status::Modn {
            let text = with_modn(defaults.as_deref().unwrap_or_default());
            if let Err(error) = replace(&self.defaults, defaults.as_deref(), &text) {
                let restored = match &stored {
                    Some(before) => replace(&self.entry, Some(&entry), before),
                    None => fs::remove_file(&self.entry).map_err(Into::into),
                };
                return Err(match restored {
                    Ok(()) => error,
                    Err(second) => error.context(format!(
                        "cannot restore {}: {second:#}",
                        self.entry.display()
                    )),
                });
            }
        }
        Ok(Outcome::Registered)
    }

    fn unregister(&self) -> Result<Outcome> {
        if text_of(&self.entry)?.is_none() {
            return Ok(Outcome::NotRegistered);
        }
        let defaults = text_of(&self.defaults)?;
        let text = defaults.as_deref().unwrap_or_default();
        let owner = owner_in(text);
        let without = without_modn(text);
        if without != text {
            replace(&self.defaults, defaults.as_deref(), &without)?;
        }
        fs::remove_file(&self.entry)?;
        Ok(if owner == Status::Modn {
            Outcome::Unregistered
        } else {
            Outcome::LeftOtherHandler
        })
    }
}

fn entry_text(command: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Modn\nComment=Opens nxm:// links from Nexus Mods\n\
         Exec={command}\nNoDisplay=true\nMimeType={SCHEME};\n"
    )
}

fn is_ours(programs: &str) -> bool {
    programs.split(';').next().map(str::trim) == Some(ENTRY)
}

fn owner_in(text: &str) -> Status {
    let mut handlers = handlers_in(text).peekable();
    if handlers.peek().is_none() {
        Status::Unset
    } else if handlers.all(is_ours) {
        Status::Modn
    } else {
        Status::OtherProgram
    }
}

fn handlers_in(text: &str) -> impl Iterator<Item = &str> {
    default_lines(text).filter_map(|(inside, line)| programs_in(line).filter(|_| inside))
}

fn default_lines(text: &str) -> impl Iterator<Item = (bool, &str)> {
    let mut inside = false;
    text.split_inclusive('\n').map(move |line| {
        if line.trim_start().starts_with('[') {
            inside = line.trim() == SECTION;
        }
        (inside, line)
    })
}

fn value_in(line: &str) -> Option<&str> {
    let (name, programs) = line.split_once('=')?;
    (name.trim() == SCHEME).then_some(programs.trim())
}

fn programs_in(line: &str) -> Option<&str> {
    value_in(line).filter(|programs| !programs.is_empty())
}

fn with_programs(line: &str, before: &str, after: &str) -> String {
    let value = line.find('=').map_or(0, |equals| equals + 1);
    line[..value].to_owned() + &line[value..].replacen(before, after, 1)
}

fn with_modn(text: &str) -> String {
    let text = without_modn(text);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let other = handlers_in(&text).next().is_some();
    let mut added = false;
    let mut result = String::new();
    for (inside, line) in default_lines(&text) {
        if inside && let Some(programs) = programs_in(line) {
            result += &with_programs(line, programs, &format!("{ENTRY};{programs}"));
            continue;
        }
        if inside && value_in(line) == Some("") {
            continue;
        }
        result += line;
        if inside && !other && !added {
            added = true;
            if !line.ends_with('\n') {
                result += end;
            }
            result += &format!("{SCHEME}={ENTRY}{end}");
        }
    }
    if !other && !added {
        if !result.is_empty() && !result.ends_with('\n') {
            result += end;
        }
        result += &format!("{SECTION}{end}{SCHEME}={ENTRY}{end}");
    }
    result
}

fn without_modn(text: &str) -> String {
    let mut result = String::new();
    for (inside, line) in default_lines(text) {
        let programs = programs_in(line).filter(|_| inside);
        let Some(programs) = programs.filter(|programs| programs.contains(ENTRY)) else {
            result += line;
            continue;
        };
        let others: Vec<&str> = programs
            .split(';')
            .filter(|program| program.trim() != ENTRY)
            .collect();
        if others.iter().any(|program| !program.trim().is_empty()) {
            result += &with_programs(line, programs, &others.join(";"));
        }
    }
    result
}

fn text_of(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn replace(path: &Path, before: Option<&str>, text: &str) -> Result<()> {
    let target = match fs::canonicalize(path) {
        Ok(target) => target,
        Err(_) if fs::symlink_metadata(path).is_ok() => {
            bail!("{} is a link to a missing file", path.display())
        }
        Err(_) => path.to_owned(),
    };
    let new = target.with_extension("modn-new");
    let write = || -> Result<()> {
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&new, text)?;
        if let Ok(old) = fs::metadata(&target) {
            fs::set_permissions(&new, old.permissions())?;
        }
        if text_of(&target)?.as_deref() != before {
            bail!("another program changed it");
        }
        Ok(fs::rename(&new, &target)?)
    };
    write()
        .inspect_err(|_| drop(fs::remove_file(&new)))
        .with_context(|| format!("cannot write {}", target.display()))
}

#[cfg(test)]
#[path = "desktop_entry_tests.rs"]
mod tests;
