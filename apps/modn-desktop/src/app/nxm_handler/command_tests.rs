use super::*;
use std::path::PathBuf;

fn backend() -> Backend {
    Backend {
        binary: PathBuf::from(r"C:\Modn\modn.exe"),
        state: PathBuf::from(r"C:\Modn State\state"),
        data: None,
        modules: None,
        evidence: Some(PathBuf::from(r"C:\Modn\evidence")),
        inactivity_timeout: None,
    }
}

#[test]
fn the_command_replays_the_backend_configuration_and_the_link() {
    let command =
        command_line(Path::new(r"C:\Modn\modn-desktop.exe"), &backend()).expect("command");
    assert_eq!(
        command,
        r#""C:\Modn\modn-desktop.exe" --backend "C:\Modn\modn.exe" --state-dir "C:\Modn State\state" --evidence-dir "C:\Modn\evidence" "%1""#
    );
    let mut odd = backend();
    odd.state = PathBuf::from(r"C:\100%\state");
    assert!(command_line(Path::new(r"C:\m.exe"), &odd).is_err());
    let args = [
        OsString::from("--state-dir"),
        OsString::from(NXM_HANDLER_FLAGS[1]),
    ];
    assert_eq!(action_in(&args), Some(Action::Unregister));
    assert_eq!(action_in(&[OsString::from("nxm://a")]), None);
}
