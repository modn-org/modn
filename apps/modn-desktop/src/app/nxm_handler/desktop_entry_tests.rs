use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let name = format!(
            "modn-nxm-entry-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        );
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    fn with(defaults: &str) -> Self {
        let home = Self::new();
        fs::create_dir_all(home.0.join("config")).expect("config");
        fs::write(home.0.join("config/mimeapps.list"), defaults).expect("defaults");
        home
    }

    fn handler(&self) -> Handler {
        self.handler_of(LaunchProfile::Standard)
    }

    fn handler_of(&self, launch_profile: LaunchProfile) -> Handler {
        Handler::at(&self.0.join("data"), &self.0.join("config"), launch_profile)
    }

    fn apply(&self, action: Action, command: &str) -> Outcome {
        self.handler().apply(action, command).expect("apply")
    }

    fn defaults(&self) -> String {
        fs::read_to_string(self.0.join("config/mimeapps.list")).expect("defaults")
    }

    fn entry(&self) -> Option<String> {
        fs::read_to_string(self.0.join("data/applications").join(ENTRY)).ok()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const OTHERS: &str = "[Added Associations]
x-scheme-handler/nxm=vortex.desktop;
[Default Applications]
text/html=firefox.desktop
x-scheme-handler/nxm=vortex.desktop;other.desktop;
x-scheme-handler/nxm-protocol=vortex.desktop
[Removed Associations]
text/plain=vim.desktop
";

#[test]
fn a_registration_without_a_previous_handler_leaves_nothing_behind() {
    let home = Home::new();
    assert_eq!(home.handler().status(), Status::Unset);
    assert_eq!(home.apply(Action::Unregister, ""), Outcome::NotRegistered);
    assert_eq!(home.apply(Action::Register, "modn %u"), Outcome::Registered);
    assert_eq!(home.handler().status(), Status::Modn);
    let entry = home.entry().expect("entry");
    assert!(entry.contains("\nExec=modn %u\n"), "{entry}");
    assert!(
        entry.contains("\nMimeType=x-scheme-handler/nxm;\n"),
        "{entry}"
    );
    assert_eq!(
        home.apply(Action::Register, "modn %u"),
        Outcome::AlreadyRegistered
    );
    assert_eq!(home.apply(Action::Unregister, ""), Outcome::Unregistered);
    assert_eq!(home.handler().status(), Status::Unset);
    assert_eq!(home.entry(), None);
    assert_eq!(home.defaults(), "[Default Applications]\n");
}

#[test]
fn the_previous_handler_comes_back_and_other_lines_stay() {
    let home = Home::with(OTHERS);
    assert_eq!(home.handler().status(), Status::OtherProgram);
    assert_eq!(home.apply(Action::Register, "modn %u"), Outcome::Registered);
    let expected = OTHERS.replace(
        "[Default Applications]\ntext/html=firefox.desktop\nx-scheme-handler/nxm=vortex.desktop;other.desktop;\n",
        "[Default Applications]\ntext/html=firefox.desktop\nx-scheme-handler/nxm=org.modn.desktop.nxm.desktop;vortex.desktop;other.desktop;\n",
    );
    assert_eq!(home.defaults(), expected);
    assert_eq!(
        home.apply(Action::Register, "modn --state-dir /new %u"),
        Outcome::Registered
    );
    assert_eq!(home.apply(Action::Unregister, ""), Outcome::Unregistered);
    assert_eq!(home.handler().status(), Status::OtherProgram);
    assert_eq!(home.defaults(), OTHERS);
}

#[test]
fn only_the_item_of_modn_goes_and_line_ends_stay() {
    for others in [
        "[Default Applications]\r\nx-scheme-handler/nxm=vortex.desktop\r\n[Added Associations]\r\n",
        "[Default Applications]\na=b\n\n[Default Applications]\nx-scheme-handler/nxm = vortex.desktop;\n",
        "[Default Applications]\nx-scheme-handler/nxm=one.desktop\nx-scheme-handler/nxm=two.desktop\n",
        "# a comment\n[Default Applications]\nx-scheme-handler/nxm=vortex.desktop",
        "[Added Associations]\r\na=b\r\n[Default Applications]\r\n",
    ] {
        let home = Home::with(others);
        home.apply(Action::Register, "modn %u");
        assert_eq!(home.handler().status(), Status::Modn, "{others:?}");
        let ends = |text: &str| (text.matches("\r\n").count(), text.matches('\n').count());
        let (pairs, all) = ends(&home.defaults());
        assert!(pairs == 0 || pairs == all, "{:?}", home.defaults());
        assert_eq!(home.apply(Action::Unregister, ""), Outcome::Unregistered);
        assert_eq!(home.defaults(), others);
    }
}

#[test]
fn a_program_that_the_user_added_after_modn_stays() {
    let home = Home::new();
    home.apply(Action::Register, "modn %u");
    let text = home
        .defaults()
        .replace(ENTRY, &format!("{ENTRY};vortex.desktop"));
    fs::write(home.0.join("config/mimeapps.list"), text).expect("defaults");
    assert_eq!(home.handler().status(), Status::Modn);
    assert_eq!(home.apply(Action::Unregister, ""), Outcome::Unregistered);
    assert_eq!(
        home.defaults(),
        "[Default Applications]\nx-scheme-handler/nxm=vortex.desktop\n"
    );
}

#[test]
fn a_change_of_another_program_is_not_overwritten() {
    let home = Home::with(OTHERS);
    let list = home.0.join("config/mimeapps.list");
    let error = replace(&list, Some("before"), "after").expect_err("changed");
    assert!(format!("{error:#}").contains("another program changed"));
    assert_eq!(home.defaults(), OTHERS);
    assert!(!list.with_extension("modn-new").exists());
}

#[test]
fn an_empty_line_does_not_hide_modn_and_an_odd_value_keeps_its_key() {
    let home = Home::with("[Default Applications]\nx-scheme-handler/nxm=\na=b\n");
    home.apply(Action::Register, "modn %u");
    assert_eq!(
        home.defaults(),
        format!("[Default Applications]\n{SCHEME}={ENTRY}\na=b\n")
    );

    let odd = "[Default Applications]\nx-scheme-handler/nxm=nxm\n";
    let home = Home::with(odd);
    home.apply(Action::Register, "modn %u");
    assert_eq!(
        home.defaults(),
        format!("[Default Applications]\n{SCHEME}={ENTRY};nxm\n")
    );
    home.apply(Action::Unregister, "");
    assert_eq!(home.defaults(), odd);
}

#[test]
fn a_failed_registration_leaves_no_file_behind() {
    let home = Home::new();
    fs::create_dir_all(home.0.join("config/mimeapps.modn-new")).expect("blocked name");
    assert!(home.handler().apply(Action::Register, "modn %u").is_err());
    assert_eq!(home.entry(), None);

    let relative = Handler::at(
        Path::new("data"),
        Path::new("config"),
        LaunchProfile::Standard,
    );
    let error = relative
        .apply(Action::Register, "modn %u")
        .expect_err("relative");
    assert!(error.to_string().contains("HOME"), "{error}");
}

#[test]
fn a_later_handler_from_another_program_is_left_in_place() {
    let home = Home::new();
    home.apply(Action::Register, "modn %u");
    let later = "[Default Applications]\nx-scheme-handler/nxm=vortex.desktop\n";
    fs::write(home.0.join("config/mimeapps.list"), later).expect("defaults");
    assert_eq!(home.handler().status(), Status::OtherProgram);
    assert_eq!(
        home.apply(Action::Unregister, ""),
        Outcome::LeftOtherHandler
    );
    assert_eq!(home.defaults(), later);
    assert_eq!(home.entry(), None);
}

#[test]
fn a_registration_of_the_other_launch_profile_is_left_in_place() {
    use LaunchProfile::{Dev, Standard};
    for (owner, visitor, name) in [
        (Standard, Dev, "modn desktop"),
        (Dev, Standard, "modn-desktop"),
    ] {
        let home = Home::with("[Default Applications]\nx-scheme-handler/nxm=vortex.desktop\n");
        let program = home.0.join(name);
        fs::write(&program, "app").expect("program");
        let flag = if owner.is_dev() { "--dev " } else { "" };
        let mut path = program.display().to_string();
        if name.contains(' ') {
            path = format!("\"{path}\"");
        }
        let command = format!("{path} {flag}--backend \"/modn\" %u");
        let registered = home.handler_of(owner).apply(Action::Register, &command);
        assert_eq!(registered.expect("register"), Outcome::Registered);
        let before = (home.defaults(), home.entry());

        let other = home.handler_of(visitor);
        assert_eq!(other.status(), Status::OtherProgram);
        for action in [Action::Register, Action::Unregister] {
            let outcome = other.apply(action, "other command").expect("refuse");
            assert_eq!(outcome, Outcome::HeldByOtherModn);
            assert_eq!((home.defaults(), home.entry()), before);
        }
        assert_eq!(home.handler_of(owner).status(), Status::Modn);

        fs::remove_file(&program).expect("delete the owner");
        let outcome = other.apply(Action::Unregister, "").expect("unregister");
        assert_eq!(outcome, Outcome::Unregistered);
        assert_eq!(
            handlers_in(&home.defaults()).collect::<Vec<_>>(),
            ["vortex.desktop"]
        );
    }
}

#[test]
fn an_unreadable_list_of_defaults_is_not_replaced() {
    let home = Home::new();
    let list = home.0.join("config/mimeapps.list");
    fs::create_dir_all(list.parent().expect("config")).expect("config");
    fs::write(&list, b"[Default Applications]\ntext/html=\xff\n").expect("defaults");
    assert!(home.handler().apply(Action::Register, "modn %u").is_err());
    assert_eq!(home.entry(), None);
    assert!(fs::read(&list).expect("list").contains(&0xff));
}

#[cfg(unix)]
#[test]
fn a_linked_list_of_defaults_stays_a_link() {
    let home = Home::new();
    fs::create_dir_all(home.0.join("config")).expect("config");
    let real = home.0.join("dotfiles.list");
    fs::write(&real, "").expect("list");
    let link = home.0.join("config/mimeapps.list");
    std::os::unix::fs::symlink(&real, &link).expect("link");
    let private = std::os::unix::fs::PermissionsExt::from_mode(0o600);
    fs::set_permissions(&real, private).expect("mode");
    home.apply(Action::Register, "modn %u");
    assert!(fs::symlink_metadata(&link).expect("link").is_symlink());
    assert!(fs::read_to_string(&real).expect("list").contains(ENTRY));
    let mode = fs::metadata(&real).expect("list").permissions();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
        0o600
    );

    home.apply(Action::Unregister, "");
    fs::remove_file(&real).expect("dangling");
    assert!(home.handler().apply(Action::Register, "modn %u").is_err());
    assert!(fs::symlink_metadata(&link).expect("link").is_symlink());
}
