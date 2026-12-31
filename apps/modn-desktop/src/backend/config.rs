use super::Backend;
use anyhow::{Context, Result, bail};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const DEFAULT_THEME_FLAG: &str = "--default-theme";
pub(crate) const DEV_FLAG: &str = "--dev";
pub(crate) const NXM_HANDLER_FLAGS: [&str; 2] =
    ["--register-nxm-handler", "--unregister-nxm-handler"];
pub(crate) const SILENT_FLAG: &str = "--silent";

const DEV_IDENTIFIER: &str = "org.modn.desktop.dev";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LaunchProfile {
    #[default]
    Standard,
    Dev,
}

impl LaunchProfile {
    pub(crate) fn from_args(args: &[OsString]) -> Self {
        if args
            .iter()
            .any(|arg| arg.as_os_str() == OsStr::new(DEV_FLAG))
        {
            Self::Dev
        } else {
            Self::Standard
        }
    }

    pub(crate) const fn is_dev(self) -> bool {
        matches!(self, Self::Dev)
    }

    pub(crate) const fn identifier(self) -> Option<&'static str> {
        match self {
            Self::Standard => None,
            Self::Dev => Some(DEV_IDENTIFIER),
        }
    }

    pub(crate) const fn window_title(self) -> &'static str {
        match self {
            Self::Standard => "Modn",
            Self::Dev => "Modn (Dev)",
        }
    }

    pub(crate) const fn state_dir_name(self) -> &'static str {
        match self {
            Self::Standard => "modn",
            Self::Dev => "modn-dev",
        }
    }
}

pub(super) const CLI_FILE: &str = if cfg!(windows) { "modn.exe" } else { "modn" };

pub(super) struct LaunchDefaults<'a> {
    pub exe_dir: Option<&'a Path>,
    pub data_home: Option<&'a Path>,
}

pub(super) fn data_home() -> Option<PathBuf> {
    data_home_in(|name| std::env::var_os(name))
}

pub(super) fn data_home_in(read: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = |name: &str| {
        read(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let local = folder("LOCALAPPDATA");
    if cfg!(windows) {
        return local;
    }
    local
        .or_else(|| folder("XDG_STATE_HOME"))
        .or_else(|| Some(folder("HOME")?.join(".local/state")))
}

#[cfg(test)]
impl LaunchDefaults<'_> {
    pub(super) fn empty() -> Self {
        Self {
            exe_dir: None,
            data_home: None,
        }
    }
}

fn is_nxm_link(value: &str) -> bool {
    value
        .get(..6)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("nxm://"))
}

pub(crate) fn has_default_theme_flag(args: &[OsString]) -> bool {
    args.iter()
        .any(|arg| arg.as_os_str() == OsStr::new(DEFAULT_THEME_FLAG))
}

pub(crate) fn has_silent_flag(args: &[OsString]) -> bool {
    args.iter()
        .any(|arg| arg.as_os_str() == OsStr::new(SILENT_FLAG))
}

fn is_bare_flag(arg: &OsStr) -> bool {
    arg == OsStr::new(DEFAULT_THEME_FLAG)
        || arg == OsStr::new(DEV_FLAG)
        || arg == OsStr::new(SILENT_FLAG)
        || arg
            .to_str()
            .is_some_and(|text| is_nxm_link(text) || NXM_HANDLER_FLAGS.contains(&text))
}

pub(super) fn parse_args_with<I>(args: I, defaults: LaunchDefaults<'_>) -> Result<Backend>
where
    I: IntoIterator<Item = OsString>,
{
    let mut args = args.into_iter();
    let mut result = Backend::empty();
    let mut profile = LaunchProfile::Standard;
    while let Some(flag) = args.next() {
        if flag.as_os_str() == OsStr::new(DEV_FLAG) {
            profile = LaunchProfile::Dev;
            continue;
        }
        if is_bare_flag(flag.as_os_str()) {
            continue;
        }
        let value = PathBuf::from(
            args.next()
                .context("Each option requires an absolute path")?,
        );
        if !value.is_absolute() {
            bail!("Configuration paths must be absolute");
        }
        match flag.to_str() {
            Some("--backend") => result.binary = fs::canonicalize(value)?,
            Some("--state-dir") => result.state = value,
            Some("--data-dir") => result.data = Some(value),
            Some("--module-dir") => result.modules = Some(fs::canonicalize(value)?),
            Some("--evidence-dir") => result.evidence = Some(value),
            _ => bail!(
                "Unknown option. Use [--backend EXE] [--state-dir DIR]; optional --data-dir, --module-dir, --evidence-dir, --default-theme, --dev, --register-nxm-handler, --unregister-nxm-handler, --silent"
            ),
        }
    }
    if result.binary.as_os_str().is_empty() {
        let sibling = defaults
            .exe_dir
            .map(|folder| folder.join(CLI_FILE))
            .filter(|file| file.is_file());
        let Some(sibling) = sibling else {
            bail!(
                "Cannot find {CLI_FILE} next to the Modn Desktop program. Reinstall Modn or pass --backend <absolute {CLI_FILE}>."
            );
        };
        result.binary = fs::canonicalize(sibling)?;
    }
    if result.state.as_os_str().is_empty() {
        let base = result.data.as_deref().or(defaults.data_home);
        let Some(base) = base.filter(|path| path.is_absolute()) else {
            bail!(
                "Cannot determine default manager state directory because {} is not set. Pass --state-dir <absolute manager directory>.",
                if cfg!(windows) {
                    "LOCALAPPDATA"
                } else {
                    "HOME"
                }
            );
        };
        result.state = base.join(profile.state_dir_name());
    }
    if !result.binary.is_file() || !result.state.is_absolute() {
        bail!(
            "Launch with --backend <absolute {CLI_FILE}> --state-dir <absolute manager directory>"
        );
    }
    #[cfg(windows)]
    if !result
        .binary
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        bail!("The fixed Windows backend must be an .exe file");
    }
    Ok(result)
}
