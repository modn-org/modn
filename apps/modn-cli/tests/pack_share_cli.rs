//! `modn pack share` serves a signed pack with its archive from one process,
//! and `modn pack import <ticket>` installs it in another, after the
//! signature check and the trust-on-first-use signer check pass.
//!
//! The test build reads `MODN_TEST_PACK_PEER_LOCAL`, so both processes dial
//! direct local addresses without relays or discovery.

#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/github_mock.rs"]
mod github_mock;
#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/pack_publish.rs"]
mod pack_publish;

use catalog::error;
use main_bucket::SeededCommand;
use pack_publish::{install_base, keygen, managed, setup, text, uninstall_base, Setup};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Output, Stdio};

fn command(setup: &Setup, args: &[&str]) -> SeededCommand {
    let mut command = main_bucket::command(env!("CARGO_BIN_EXE_modn"));
    command
        .arg("--state-dir")
        .arg(&setup.fixture.state)
        .env("MODN_GAME_MODULES_DIR", &setup.fixture.modules)
        .env("MODN_TEST_PACK_PEER_LOCAL", "1")
        .env("APPDATA", setup.fixture.temp.path().join("appdata"))
        .env(
            "MODN_APPDATA",
            setup.fixture.temp.path().join("modn-appdata"),
        )
        .args(args);
    command
}

/// A running `modn pack share`, killed on drop.
struct Share {
    child: Child,
    report: Value,
    _command: SeededCommand,
}

impl Drop for Share {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn share(setup: &Setup, key: &Path, extra: &[&str]) -> Share {
    let key = text(key);
    let archive = text(&setup.archive);
    let mut args = vec!["--json", "pack", "share", "--key", &key, "--file", &archive];
    args.extend_from_slice(extra);
    let mut seeded = command(setup, &args);
    let mut child = seeded
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn share");
    let mut line = String::new();
    BufReader::new(child.stdout.take().expect("stdout"))
        .read_line(&mut line)
        .expect("ticket line");
    let report = serde_json::from_str(&line).unwrap_or_else(|_| {
        let _ = child.kill();
        panic!("share printed no report: {line:?}")
    });
    Share {
        child,
        report,
        _command: seeded,
    }
}

fn import(setup: &Setup, ticket: &str) -> Output {
    command(setup, &["--json", "pack", "import", ticket, "--yes"])
        .output()
        .expect("run import")
}

#[test]
fn a_shared_pack_imports_from_its_ticket_and_keeps_its_endpoint_id() {
    let setup = setup();
    let key = keygen(&setup, "author");
    install_base(&setup);

    let refused = command(
        &setup,
        &[
            "--json",
            "pack",
            "share",
            "--key",
            &text(&key),
            "--file",
            &text(&setup.archive),
        ],
    )
    .stdin(Stdio::null())
    .output()
    .expect("run share");
    assert!(!refused.status.success());
    assert!(error(&refused).contains("--yes"), "{}", error(&refused));

    let first = share(&setup, &key, &["--yes"]);
    let ticket = first.report["ticket"].as_str().expect("ticket").to_owned();
    let endpoint = first.report["endpoint"].clone();
    assert_eq!(
        first.report["shared"],
        serde_json::json!(["pack.json", "pack.json.minisig", "pack.pub", "base-1.0.zip"])
    );

    uninstall_base(&setup);
    let imported = import(&setup, &ticket);
    assert!(imported.status.success(), "{}", error(&imported));
    assert!(
        error(&imported).contains("first use"),
        "{}",
        error(&imported)
    );
    assert_eq!(managed(&setup), 1);
    drop(first);

    let second = share(&setup, &key, &[]);
    assert_eq!(
        second.report["endpoint"], endpoint,
        "the endpoint ID changed"
    );
    uninstall_base(&setup);
    let again = import(&setup, second.report["ticket"].as_str().expect("ticket"));
    assert!(again.status.success(), "{}", error(&again));
    assert!(!error(&again).contains("first use"), "{}", error(&again));
    assert_eq!(managed(&setup), 1);
}

#[test]
fn an_unsigned_share_needs_allow_unsigned() {
    let setup = setup();
    install_base(&setup);
    let archive = text(&setup.archive);
    let mut seeded = command(
        &setup,
        &["--json", "pack", "share", "--file", &archive, "--yes"],
    );
    let mut child = seeded
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn share");
    let mut line = String::new();
    BufReader::new(child.stdout.take().expect("stdout"))
        .read_line(&mut line)
        .expect("ticket line");
    let shared = Share {
        report: serde_json::from_str(&line).expect("report"),
        child,
        _command: seeded,
    };
    let ticket = shared.report["ticket"].as_str().expect("ticket");
    uninstall_base(&setup);

    let refused = import(&setup, ticket);
    assert!(!refused.status.success());
    assert!(
        error(&refused).contains("--allow-unsigned"),
        "{}",
        error(&refused)
    );
    assert_eq!(managed(&setup), 0);

    let allowed = command(
        &setup,
        &[
            "--json",
            "pack",
            "import",
            ticket,
            "--yes",
            "--allow-unsigned",
        ],
    )
    .output()
    .expect("run import");
    assert!(allowed.status.success(), "{}", error(&allowed));
    assert_eq!(managed(&setup), 1);
}
