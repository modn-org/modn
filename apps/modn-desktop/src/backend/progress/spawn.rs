use super::super::Backend;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};

// xdg-open selects the program of the desktop with these, and on KDE it reports
// success without a KDE_SESSION_VERSION although it opens nothing.
#[cfg(any(target_os = "linux", test))]
const SESSION: [&str; 26] = [
    "HOME",
    "LANG",
    "LC_ALL",
    "TMPDIR",
    "BROWSER",
    "DISPLAY",
    "XAUTHORITY",
    "WAYLAND_DISPLAY",
    "DBUS_SESSION_BUS_ADDRESS",
    "DESKTOP_SESSION",
    "KDE_FULL_SESSION",
    "KDE_SESSION_VERSION",
    "XDG_CONFIG_DIRS",
    "XDG_CONFIG_HOME",
    "XDG_CURRENT_DESKTOP",
    "XDG_DATA_DIRS",
    "XDG_DATA_HOME",
    "XDG_RUNTIME_DIR",
    "XDG_SESSION_TYPE",
    "XDG_STATE_HOME",
    "XMODIFIERS",
    "GTK_IM_MODULE",
    "QT_IM_MODULE",
    "USER",
    "LOGNAME",
    "SHELL",
];

#[cfg(any(target_os = "linux", test))]
fn session(
    read: impl Fn(&str) -> Option<OsString>,
) -> impl Iterator<Item = (&'static str, OsString)> {
    SESSION.into_iter().filter_map(move |name| {
        let value = read(name).filter(|value| !value.is_empty())?;
        Some((name, value))
    })
}

pub(crate) fn spawn(backend: &Backend, args: &[OsString], stdin: Stdio) -> io::Result<Child> {
    let mut command = Command::new(&backend.binary);
    command.args([
        OsString::from("--json"),
        OsString::from("--state-dir"),
        backend.state.clone().into_os_string(),
    ]);
    command
        .args(args)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.env_clear();
    for name in [
        "SystemRoot",
        "MODN_CACHE",
        "MODN_STORE_LIBRARIES",
        "MODN_APPDATA",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    if let Some(value) = std::env::var_os("MODN_NEXUS_API_KEY").filter(|value| !value.is_empty()) {
        command.env("MODN_NEXUS_API_KEY", value);
    }
    if let Some(value) = std::env::var_os("SystemDrive").filter(|value| is_windows_drive(value)) {
        command.env("SystemDrive", value);
    }
    for name in [
        "TEMP",
        "TMP",
        "APPDATA",
        "PROGRAMDATA",
        "PROGRAMFILES",
        "PROGRAMFILES(X86)",
        "USERPROFILE",
    ] {
        if let Some(value) = std::env::var_os(name)
            && is_absolute_windows_path(&value)
        {
            command.env(name, value);
        }
    }
    #[cfg(target_os = "linux")]
    command.envs(session(|name| std::env::var_os(name)));
    if let Some(raw_path) = std::env::var_os("PATH")
        && let Some(sanitized) = sanitize_path(&raw_path)
    {
        command.env("PATH", sanitized);
    }
    if let Some(modules) = &backend.modules {
        command.env("MODN_GAME_MODULES_DIR", modules);
    } else if let Some(value) = std::env::var_os("MODN_GAME_MODULES_DIR") {
        command.env("MODN_GAME_MODULES_DIR", value);
    }
    if let Some(data) = &backend.data {
        command.env("LOCALAPPDATA", data);
    } else if let Some(value) = std::env::var_os("LOCALAPPDATA") {
        command.env("LOCALAPPDATA", value);
    }
    #[cfg(feature = "verification")]
    if let Some(value) = std::env::var_os("MODN_TEST_PROVIDER_SERVER") {
        command.env("MODN_TEST_PROVIDER_SERVER", value);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command.spawn()
}

fn is_absolute_windows_path(value: &OsStr) -> bool {
    Path::new(value).is_absolute()
}

fn is_windows_drive(value: &OsStr) -> bool {
    value.to_str().is_some_and(|text| {
        let bytes = text.as_bytes();
        bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
    })
}

fn sanitize_path(raw: &OsStr) -> Option<OsString> {
    let entries: Vec<std::path::PathBuf> = std::env::split_paths(raw)
        .filter(|entry| is_absolute_windows_path(entry.as_os_str()))
        .collect();
    if entries.is_empty() {
        return None;
    }
    std::env::join_paths(entries).ok()
}

#[cfg(test)]
mod session_tests {
    use super::session;

    #[test]
    fn the_child_gets_the_desktop_session_without_empty_values() {
        let given: Vec<_> = session(|name| match name {
            "XDG_CURRENT_DESKTOP" => Some("KDE".into()),
            "KDE_SESSION_VERSION" => Some("6".into()),
            "XDG_STATE_HOME" => Some("".into()),
            _ => None,
        })
        .collect();
        assert_eq!(
            given,
            [
                ("KDE_SESSION_VERSION", "6".into()),
                ("XDG_CURRENT_DESKTOP", "KDE".into()),
            ]
        );
        assert!(session(|_| Some("secret".into())).all(|(name, _)| !name.contains("KEY")));
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn only_drive_qualified_temp_paths_are_forwarded() {
        for absolute in [r"C:\Users\J\AppData\Local\Temp", r"\\server\share\tmp"] {
            assert!(
                is_absolute_windows_path(OsStr::new(absolute)),
                "expected an absolute Windows path: {absolute}"
            );
        }
        for relative in ["/tmp", r"\tmp", "tmp", r"C:tmp"] {
            assert!(
                !is_absolute_windows_path(OsStr::new(relative)),
                "must not forward a non-absolute Windows path: {relative}"
            );
        }
    }

    #[test]
    fn sanitize_path_keeps_only_absolute_and_unc_entries() {
        let raw = OsStr::new(r".;relative\bin;C:rel;;C:\Program Files\Git\cmd;\\server\share\bin");
        let sanitized = sanitize_path(raw).expect("absolute entries remain");
        let kept: Vec<_> = std::env::split_paths(&sanitized).collect();
        assert_eq!(
            kept,
            vec![
                std::path::PathBuf::from(r"C:\Program Files\Git\cmd"),
                std::path::PathBuf::from(r"\\server\share\bin"),
            ]
        );
        assert_eq!(sanitize_path(OsStr::new(".;relative;C:rel;;")), None);
    }

    #[test]
    fn windows_drive_check_accepts_only_drive_colon() {
        assert!(is_windows_drive(OsStr::new("C:")));
        assert!(is_windows_drive(OsStr::new("d:")));
        for invalid in ["", "C", "C:\\", "1:", "CC:"] {
            assert!(
                !is_windows_drive(OsStr::new(invalid)),
                "must reject invalid SystemDrive: {invalid}"
            );
        }
    }
}
