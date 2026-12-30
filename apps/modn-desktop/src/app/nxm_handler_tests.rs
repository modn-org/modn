use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Scratch {
    path: String,
}

impl Scratch {
    fn new() -> Self {
        let path = format!(
            r"Software\ModnTest-nxm-handler-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        );
        CURRENT_USER.remove_tree(&path).ok();
        Self { path }
    }

    fn handler(&self) -> Handler<'static> {
        self.handler_of(LaunchProfile::Standard)
    }

    fn handler_of(&self, launch_profile: LaunchProfile) -> Handler<'static> {
        Handler::at(CURRENT_USER, self.path.clone(), launch_profile)
    }

    fn command(&self) -> Option<String> {
        CURRENT_USER
            .open(format!(r"{}\{COMMAND}", self.path))
            .ok()?
            .get_string("")
            .ok()
    }

    fn exists(&self) -> bool {
        CURRENT_USER.open(&self.path).is_ok()
    }

    fn set_command(&self, command: &str) {
        CURRENT_USER
            .create(format!(r"{}\{COMMAND}", self.path))
            .and_then(|key| key.set_string("", command))
            .expect("scratch command");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        CURRENT_USER.remove_tree(&self.path).ok();
    }
}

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
    let args = [
        OsString::from("--state-dir"),
        OsString::from(NXM_HANDLER_FLAGS[1]),
    ];
    assert_eq!(action_in(&args), Some(Action::Unregister));
    assert_eq!(action_in(&[OsString::from("nxm://a")]), None);
}

#[test]
fn a_new_registration_is_removed_entirely() {
    let scratch = Scratch::new();
    let handler = scratch.handler();
    assert_eq!(
        handler
            .apply(Action::Register, "modn %1")
            .expect("register"),
        Outcome::Registered
    );
    assert_eq!(scratch.command().as_deref(), Some("modn %1"));
    assert_eq!(
        handler
            .apply(Action::Register, "modn %1")
            .expect("register"),
        Outcome::AlreadyRegistered
    );
    assert_eq!(
        handler.apply(Action::Unregister, "").expect("unregister"),
        Outcome::Unregistered
    );
    assert!(!scratch.exists());
    assert_eq!(
        handler.apply(Action::Unregister, "").expect("unregister"),
        Outcome::NotRegistered
    );
}

#[test]
fn unregistering_restores_the_previous_handler() {
    let scratch = Scratch::new();
    scratch.set_command("other %1");
    let handler = scratch.handler();
    assert_eq!(
        handler
            .apply(Action::Register, "modn a %1")
            .expect("register"),
        Outcome::Registered
    );
    assert_eq!(
        handler
            .apply(Action::Register, "modn b %1")
            .expect("register"),
        Outcome::Registered
    );
    assert_eq!(scratch.command().as_deref(), Some("modn b %1"));
    assert_eq!(
        handler.apply(Action::Unregister, "").expect("unregister"),
        Outcome::Unregistered
    );
    assert_eq!(
        scratch.command().as_deref(),
        Some("other %1"),
        "the first handler is back"
    );
    let key = CURRENT_USER.open(&scratch.path).expect("key");
    assert!(key.get_string(MODN_COMMAND).is_err() && key.get_string(PREVIOUS_COMMAND).is_err());
}

#[test]
fn a_later_handler_from_another_program_is_left_in_place() {
    let scratch = Scratch::new();
    scratch.set_command("other %1");
    let handler = scratch.handler();
    assert_eq!(
        handler.apply(Action::Unregister, "").expect("unregister"),
        Outcome::NotRegistered
    );
    assert_eq!(scratch.command().as_deref(), Some("other %1"));
    handler
        .apply(Action::Register, "modn %1")
        .expect("register");
    scratch.set_command("third %1");
    assert_eq!(
        handler.apply(Action::Unregister, "").expect("unregister"),
        Outcome::LeftOtherHandler
    );
    assert_eq!(scratch.command().as_deref(), Some("third %1"));
    assert_eq!(
        handler.apply(Action::Unregister, "").expect("unregister"),
        Outcome::NotRegistered
    );
}

#[test]
fn a_registration_of_the_other_launch_profile_is_left_in_place() {
    use LaunchProfile::{Dev, Standard};
    for (owner, visitor) in [(Standard, Dev), (Dev, Standard)] {
        let scratch = Scratch::new();
        scratch.set_command("vortex %1");
        let folder =
            std::env::temp_dir().join(format!("Modn --dev {}", scratch.path.replace('\\', "-")));
        std::fs::create_dir_all(&folder).expect("folder");
        let exe = folder.join("modn-desktop.exe");
        std::fs::write(&exe, b"app").expect("app");
        let command = command_line(&exe, &backend(), owner).expect("command");
        scratch
            .handler_of(owner)
            .apply(Action::Register, &command)
            .expect("register");

        let other = scratch.handler_of(visitor);
        assert_eq!(other.status(), Status::OtherProgram);
        for action in [Action::Register, Action::Unregister] {
            assert_eq!(
                other.apply(action, "other command").expect("refuse"),
                Outcome::HeldByOtherModn
            );
            assert_eq!(scratch.command().as_deref(), Some(command.as_str()));
        }

        let handler = scratch.handler_of(owner);
        assert_eq!(handler.status(), Status::Modn);

        std::fs::remove_dir_all(&folder).expect("delete the owner");
        assert_eq!(
            other.apply(Action::Unregister, "").expect("unregister"),
            Outcome::Unregistered,
            "a deleted Modn holds nothing"
        );
        assert_eq!(scratch.command().as_deref(), Some("vortex %1"));
    }
}

#[test]
fn status_names_modn_only_while_its_own_command_is_current() {
    let scratch = Scratch::new();
    let handler = scratch.handler();
    assert_eq!(handler.status(), Status::Unset);
    scratch.set_command("other %1");
    assert_eq!(handler.status(), Status::OtherProgram);
    handler
        .apply(Action::Register, "modn %1")
        .expect("register");
    assert_eq!(handler.status(), Status::Modn);
    scratch.set_command("later %1");
    assert_eq!(handler.status(), Status::OtherProgram);
    handler.apply(Action::Unregister, "").expect("unregister");
    assert_eq!(handler.status(), Status::OtherProgram);
}
