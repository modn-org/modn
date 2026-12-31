use super::{Action, Outcome, Status};
use anyhow::{Context, Result};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const ENTRY: &str = "org.modn.desktop.nxm.desktop";
const SECTION: &str = "[Default Applications]";
const SCHEME: &str = "x-scheme-handler/nxm";
const PREVIOUS: &str = "X-Modn-Previous";

pub(crate) struct Handler {
    entry: PathBuf,
    defaults: PathBuf,
}

impl Handler {
    #[cfg(target_os = "linux")]
    pub(crate) fn current_user() -> Self {
        let folder = |name: &str, fallback: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(fallback)))
                .unwrap_or_default()
        };
        Self::at(
            &folder("XDG_DATA_HOME", ".local/share"),
            &folder("XDG_CONFIG_HOME", ".config"),
        )
    }

    pub(crate) fn at(data: &Path, config: &Path) -> Self {
        Self {
            entry: data.join("applications").join(ENTRY),
            defaults: config.join("mimeapps.list"),
        }
    }

    pub(crate) fn status(&self) -> Status {
        let current = text_of(&self.defaults).ok().flatten();
        match current.as_deref().and_then(default_in) {
            None => Status::Unset,
            Some(value) if is_ours(value) && self.entry.is_file() => Status::Modn,
            Some(_) => Status::OtherProgram,
        }
    }

    pub(crate) fn apply(&self, action: Action, command: &str) -> Result<Outcome> {
        match action {
            Action::Register => self.register(command),
            Action::Unregister => self.unregister(),
        }
    }

    fn register(&self, command: &str) -> Result<Outcome> {
        let defaults = text_of(&self.defaults)?.unwrap_or_default();
        let stored = text_of(&self.entry)?;
        let current = default_in(&defaults);
        let ours = current.is_some_and(is_ours);
        let previous = if ours {
            stored
                .as_deref()
                .and_then(|entry| value_in(entry, PREVIOUS))
        } else {
            current
        };
        let entry = entry_text(command, previous);
        if ours && stored.as_deref() == Some(&entry) {
            return Ok(Outcome::AlreadyRegistered);
        }
        replace(&self.entry, &entry)?;
        if !ours {
            replace(&self.defaults, &with_default(&defaults, Some(ENTRY)))?;
        }
        Ok(Outcome::Registered)
    }

    fn unregister(&self) -> Result<Outcome> {
        let Some(entry) = text_of(&self.entry)? else {
            return Ok(Outcome::NotRegistered);
        };
        let defaults = text_of(&self.defaults)?.unwrap_or_default();
        let ours = default_in(&defaults).is_some_and(is_ours);
        if ours {
            let previous = value_in(&entry, PREVIOUS);
            replace(&self.defaults, &with_default(&defaults, previous))?;
        }
        fs::remove_file(&self.entry)?;
        Ok(if ours {
            Outcome::Unregistered
        } else {
            Outcome::LeftOtherHandler
        })
    }
}

fn entry_text(command: &str, previous: Option<&str>) -> String {
    let previous = previous.map_or_else(String::new, |value| format!("{PREVIOUS}={value}\n"));
    format!(
        "[Desktop Entry]\nType=Application\nName=Modn\nComment=Opens nxm:// links from Nexus Mods\n\
         Exec={command}\nNoDisplay=true\nMimeType={SCHEME};\n{previous}"
    )
}

fn is_ours(value: &str) -> bool {
    value.split(';').next() == Some(ENTRY)
}

fn value_in<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| value_of(line, key))
}

fn value_of<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let (name, value) = line.split_once('=')?;
    let value = value.trim();
    (name.trim() == key && !value.is_empty()).then_some(value)
}

fn default_in(text: &str) -> Option<&str> {
    text.lines()
        .skip_while(|line| line.trim() != SECTION)
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .find_map(|line| value_of(line, SCHEME))
}

fn with_default(text: &str, value: Option<&str>) -> String {
    let mut lines = Vec::new();
    let mut added = value.map(|value| format!("{SCHEME}={value}"));
    let mut inside = false;
    for line in text.lines() {
        if line.trim_start().starts_with('[') {
            inside = line.trim() == SECTION;
            lines.push(line.to_owned());
            if inside {
                lines.extend(added.take());
            }
        } else if !inside || value_of(line, SCHEME).is_none() {
            lines.push(line.to_owned());
        }
    }
    if let Some(added) = added {
        lines.extend([SECTION.to_owned(), added]);
    }
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn text_of(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn replace(path: &Path, text: &str) -> Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let write = || {
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = target.with_extension("modn-new");
        fs::write(&new, text)?;
        fs::rename(new, &target)
    };
    write().with_context(|| format!("cannot write {}", target.display()))
}

#[cfg(test)]
#[path = "desktop_entry_tests.rs"]
mod tests;
