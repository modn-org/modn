use super::profile::{
    apply_profile, conflicts, create_profile, delete_profile, disable_mod, enable_mod,
    plan_disable, plan_profile_order, plan_profile_switch, plan_repair, profiles, repair_mod,
    set_profile_order, switch_profile,
};
use super::tests::{game, strings};
use crate::app::error::CommandError;
use std::ffi::OsString;

fn vector(words: &[&str]) -> Vec<String> {
    ["--game", "balatro", "profile"]
        .iter()
        .chain(words)
        .chain(&["--path", r"C:\games\balatro"])
        .map(ToString::to_string)
        .collect()
}

fn built(args: Result<Vec<OsString>, CommandError>) -> Vec<String> {
    strings(args.expect("valid arguments"))
}

#[test]
fn each_profile_command_names_its_installation() {
    let game = game();
    assert_eq!(strings(profiles(&game)), vector(&["list"]));
    assert_eq!(
        built(create_profile(&game, "Hard run", None)),
        vector(&["create", "Hard run"])
    );
    assert_eq!(
        built(create_profile(&game, "Hard run", Some("default"))),
        vector(&["create", "Hard run", "--clone", "default"])
    );
    assert_eq!(
        built(delete_profile(&game, "Hard run")),
        vector(&["delete", "Hard run", "--yes"])
    );
    assert_eq!(
        built(plan_profile_switch(&game, "Hard run")),
        vector(&["switch", "Hard run", "--dry-run"])
    );
    assert_eq!(
        built(switch_profile(&game, "Hard run")),
        vector(&["switch", "Hard run", "--yes"])
    );
    assert_eq!(
        built(enable_mod(&game, "txn-1")),
        vector(&["enable", "txn-1", "--yes"])
    );
    assert_eq!(
        built(plan_disable(&game, "txn-1")),
        vector(&["disable", "txn-1", "--dry-run"])
    );
    assert_eq!(
        built(disable_mod(&game, "txn-1")),
        vector(&["disable", "txn-1", "--yes"])
    );
    assert_eq!(
        built(plan_repair(&game, "txn-1")),
        vector(&["repair", "txn-1", "--dry-run"])
    );
    assert_eq!(
        built(repair_mod(&game, "txn-1", 2)),
        vector(&["repair", "txn-1", "--yes", "--expect-changed=2"])
    );
    assert_eq!(
        built(apply_profile(&game, "Hard run")),
        vector(&["apply", "--profile", "Hard run", "--yes"])
    );
    assert_eq!(
        strings(conflicts(&game)),
        [
            "--game",
            "balatro",
            "conflicts",
            "--path",
            r"C:\games\balatro"
        ]
    );
}

#[test]
fn an_order_names_every_mod_and_its_profile() {
    let game = game();
    let packages = ["txn-2".to_owned(), "txn-1".to_owned()];
    let words = |mode| vector(&["order", "txn-2", "txn-1", "--profile", "Hard run", mode]);
    assert_eq!(
        built(plan_profile_order(&game, "Hard run", &packages)),
        words("--dry-run")
    );
    assert_eq!(
        built(set_profile_order(&game, "Hard run", &packages)),
        words("--yes")
    );
}

#[test]
fn a_name_cannot_become_an_option() {
    let game = game();
    for name in ["", "--yes", "-x"] {
        assert!(create_profile(&game, name, None).is_err());
        assert!(create_profile(&game, "copy", Some(name)).is_err());
        assert!(delete_profile(&game, name).is_err());
        assert!(plan_profile_switch(&game, name).is_err());
        assert!(switch_profile(&game, name).is_err());
        assert!(apply_profile(&game, name).is_err());
        assert!(enable_mod(&game, name).is_err());
        assert!(plan_disable(&game, name).is_err());
        assert!(disable_mod(&game, name).is_err());
        assert!(plan_repair(&game, name).is_err());
        assert!(repair_mod(&game, name, 0).is_err());
        assert!(plan_profile_order(&game, name, &[]).is_err());
        assert!(set_profile_order(&game, "copy", &[name.to_owned()]).is_err());
    }
}
