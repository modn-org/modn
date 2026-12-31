use super::*;
use std::path::PathBuf;

#[cfg(windows)]
pub(super) fn backend() -> Backend {
    Backend {
        binary: PathBuf::from(r"C:\Modn\modn.exe"),
        state: PathBuf::from(r"C:\Modn State\state"),
        data: None,
        modules: None,
        evidence: Some(PathBuf::from(r"C:\Modn\evidence")),
        inactivity_timeout: None,
    }
}

#[cfg(windows)]
#[test]
fn the_command_replays_the_backend_configuration_and_the_link() {
    let command = command_line(
        Path::new(r"C:\Modn\modn-desktop.exe"),
        &backend(),
        LaunchProfile::Standard,
    )
    .expect("command");
    assert_eq!(
        command,
        r#""C:\Modn\modn-desktop.exe" --backend "C:\Modn\modn.exe" --state-dir "C:\Modn State\state" --evidence-dir "C:\Modn\evidence" "%1""#
    );
    let dev_command = command_line(
        Path::new(r"C:\Modn\modn-desktop.exe"),
        &backend(),
        LaunchProfile::Dev,
    )
    .expect("dev command");
    assert_eq!(
        dev_command,
        r#""C:\Modn\modn-desktop.exe" --dev --backend "C:\Modn\modn.exe" --state-dir "C:\Modn State\state" --evidence-dir "C:\Modn\evidence" "%1""#
    );
    let mut odd = backend();
    odd.state = PathBuf::from(r"C:\100%\state");
    assert!(command_line(Path::new(r"C:\m.exe"), &odd, LaunchProfile::Standard).is_err());
}

#[test]
fn the_handler_flags_select_the_action() {
    let args = [
        OsString::from("--state-dir"),
        OsString::from(NXM_HANDLER_FLAGS[1]),
    ];
    assert_eq!(action_in(&args), Some(Action::Unregister));
    assert_eq!(action_in(&[OsString::from("nxm://a")]), None);
}

#[cfg(target_os = "linux")]
#[test]
fn the_exec_line_quotes_only_a_path_that_needs_it() {
    let mut backend = Backend {
        binary: PathBuf::from("/opt/modn/modn"),
        state: PathBuf::from("/home/a b/state"),
        data: None,
        modules: None,
        evidence: None,
        inactivity_timeout: None,
    };
    let app = Path::new("/opt/modn/modn-desktop");
    assert_eq!(
        command_line(app, &backend, LaunchProfile::Standard).expect("command"),
        "/opt/modn/modn-desktop --backend /opt/modn/modn --state-dir \"/home/a b/state\" %u"
    );
    assert!(
        command_line(
            Path::new("/opt/a=b/modn-desktop"),
            &backend,
            LaunchProfile::Dev
        )
        .is_err()
    );
    for refused in ['"', '%', '\\', '$', '`', '\n'] {
        backend.state = PathBuf::from(format!("/home/{refused}/state"));
        assert!(
            command_line(app, &backend, LaunchProfile::Dev).is_err(),
            "{refused:?}"
        );
    }
}

#[test]
fn the_launch_profile_of_a_command_is_read_with_and_without_quotes() {
    use LaunchProfile::{Dev, Standard};
    for (command, expected) in [
        ("\"/a b/app\" --dev --backend \"/m\" %u", Dev),
        ("/opt/app --dev --backend /m %u", Dev),
        ("\"/a --dev b/app\" --backend \"/m\" %u", Standard),
        ("/opt/app --backend /m --state-dir /--dev %u", Standard),
    ] {
        assert_eq!(profile_of(command), expected, "{command}");
    }
}
