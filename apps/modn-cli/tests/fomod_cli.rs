//! `modn install --fomod` resolves a FOMOD installer into a reviewed plan (#248).

#[path = "support/main_bucket.rs"]
mod main_bucket;

use modn_core::plan_document::PlanDocument;
use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Output;
use tempfile::{tempdir, TempDir};
use zip::write::SimpleFileOptions;

const CONFIG: &str = r#"<config>
  <installSteps order="Explicit">
    <installStep name="Main">
      <optionalFileGroups>
        <group name="Size" type="SelectExactlyOne">
          <plugins order="Explicit">
            <plugin name="Small">
              <description/>
              <files><file source="opt\small.archive" destination="archive\pc\mod\size.archive"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
            <plugin name="Large">
              <description/>
              <files><file source="opt\large.archive" destination="archive\pc\mod\size.archive"/></files>
              <typeDescriptor><type name="Recommended"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
  </installSteps>
</config>"#;

fn fixture() -> (TempDir, PathBuf, PathBuf, PathBuf) {
    let temp = tempdir().expect("temporary fixture");
    let game = temp.path().join("game");
    fs::create_dir_all(game.join("bin/x64")).expect("game directories");
    fs::write(game.join("bin/x64/Cyberpunk2077.exe"), b"game").expect("game marker");
    let state = temp.path().join("state");
    main_bucket::seed_state(&state);
    let archive = temp.path().join("sizes.zip");
    let mut zip = zip::ZipWriter::new(File::create(&archive).expect("archive"));
    for (name, bytes) in [
        ("fomod/ModuleConfig.xml", CONFIG.as_bytes()),
        ("opt/small.archive", b"small".as_slice()),
        ("opt/large.archive", b"large".as_slice()),
    ] {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("member");
        zip.write_all(bytes).expect("member bytes");
    }
    zip.finish().expect("closed archive");
    (temp, game, state, archive)
}

fn cli(state: &Path, game: &Path, args: &[&str]) -> Output {
    main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .args(["--game", "cyberpunk-2077", "--json", "--state-dir"])
        .arg(state)
        .args(args)
        .arg("--path")
        .arg(game)
        .output()
        .expect("real CLI process")
}

fn success(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).expect("UTF-8 JSON")
}

#[test]
fn a_selected_fomod_option_previews_and_installs_through_the_review() {
    let (temp, game, state, archive) = fixture();
    let selections = temp.path().join("choices.json");
    fs::write(&selections, r#"{"steps":{"Main":{"Size":["Small"]}}}"#).expect("selections");
    let fomod = format!("--fomod={}", selections.display());
    let path = archive.to_str().expect("UTF-8 path");

    let json = success(&cli(&state, &game, &["install", path, "--dry-run", &fomod]));
    let value: Value = serde_json::from_str(&json).expect("JSON");
    assert_eq!(value["fomod_choices"][0]["plugins"][0], "Small");
    assert_eq!(value["operations"][0]["source"], "opt/small.archive");
    assert!(
        !game.join("archive/pc/mod/size.archive").exists(),
        "dry run writes nothing"
    );
    let document = PlanDocument::decode(&json).expect("plan document");

    success(&cli(
        &state,
        &game,
        &[
            "install",
            path,
            "--yes",
            &fomod,
            "--review",
            document.review_identity().as_str(),
        ],
    ));
    assert_eq!(
        fs::read(game.join("archive/pc/mod/size.archive")).expect("installed"),
        b"small"
    );
}

#[test]
fn bare_fomod_takes_defaults_and_bad_selections_are_refused() {
    let (temp, game, state, archive) = fixture();
    let path = archive.to_str().expect("UTF-8 path");
    let json = success(&cli(
        &state,
        &game,
        &["install", path, "--dry-run", "--fomod"],
    ));
    let value: Value = serde_json::from_str(&json).expect("JSON");
    assert_eq!(value["fomod_choices"][0]["plugins"][0], "Large");

    let selections = temp.path().join("bad.json");
    fs::write(
        &selections,
        r#"{"steps":{"Main":{"Size":["Small","Large"]}}}"#,
    )
    .expect("selections");
    let output = cli(
        &state,
        &game,
        &[
            "install",
            path,
            "--dry-run",
            &format!("--fomod={}", selections.display()),
        ],
    );
    assert!(!output.status.success());
    let error: Value = serde_json::from_slice(&output.stderr).expect("JSON error");
    assert_eq!(error["error"], "INVALID_ARGUMENTS", "{error}");
    assert!(
        error["message"]
            .as_str()
            .is_some_and(|message| message.contains("exactly one option")),
        "{error}"
    );
}

#[test]
fn fomod_show_describes_the_installer_and_its_defaults_without_writing() {
    let (temp, game, state, archive) = fixture();
    let show = |json: bool| {
        let mut command = main_bucket::command(env!("CARGO_BIN_EXE_modn"));
        command.arg("--state-dir").arg(&state);
        if json {
            command.arg("--json");
        }
        command
            .args(["fomod", "show"])
            .arg(&archive)
            .output()
            .expect("real CLI process")
    };
    let value: Value = serde_json::from_str(&success(&show(true))).expect("schema JSON");
    assert_eq!(value["installer"], "fomod/ModuleConfig.xml");
    let group = &value["steps"][0]["groups"][0];
    assert_eq!(group["name"], "Size");
    assert_eq!(group["rule"], "exactly_one");
    assert_eq!(group["options"][1]["default_type"], "recommended");
    assert_eq!(value["defaults"][0]["plugins"][0], "Large");
    let text = success(&show(false));
    assert!(text.contains("Group Size (exactly one)"), "{text}");
    assert!(text.contains("Main / Size: Large"), "{text}");
    assert!(
        !game.join("archive").exists(),
        "fomod show wrote game files"
    );
    let plain = temp.path().join("plain.zip");
    let mut zip = zip::ZipWriter::new(File::create(&plain).expect("archive"));
    zip.start_file("a.archive", SimpleFileOptions::default())
        .expect("member");
    zip.finish().expect("closed archive");
    let output = main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .arg("--state-dir")
        .arg(&state)
        .args(["--json", "fomod", "show"])
        .arg(&plain)
        .output()
        .expect("real CLI process");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("INVALID_ARGUMENTS"));
    let output = main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .arg("--state-dir")
        .arg(&state)
        .args(["--json", "fomod", "show", "--if-present"])
        .arg(&plain)
        .output()
        .expect("real CLI process");
    assert_eq!(success(&output).trim(), "null");
    let output = main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .arg("--state-dir")
        .arg(&state)
        .args(["--json", "fomod", "show", "--if-present"])
        .arg(&archive)
        .output()
        .expect("real CLI process");
    let value: Value = serde_json::from_str(&success(&output)).expect("schema JSON");
    assert_eq!(value["installer"], "fomod/ModuleConfig.xml");
}

#[test]
fn a_duplicate_group_name_is_refused_and_show_reports_a_defaults_error() {
    let (temp, game, state, _) = fixture();
    let duplicate = CONFIG.replace(
        "</optionalFileGroups>",
        r#"<group name="Size" type="SelectExactlyOne">
          <plugins>
            <plugin name="Small">
              <description/>
              <files><file source="opt\small.archive" destination="archive\pc\mod\size.archive"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>"#,
    );
    let archive = temp.path().join("duplicate.zip");
    let mut zip = zip::ZipWriter::new(File::create(&archive).expect("archive"));
    for (name, bytes) in [
        ("fomod/ModuleConfig.xml", duplicate.as_bytes()),
        ("opt/small.archive", b"small".as_slice()),
    ] {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("member");
        zip.write_all(bytes).expect("member bytes");
    }
    zip.finish().expect("closed archive");
    let path = archive.to_str().expect("UTF-8 path");
    let install = |args: &[&str]| {
        let mut command = main_bucket::command(env!("CARGO_BIN_EXE_modn"));
        command
            .env("APPDATA", temp.path())
            .env("MODN_APPDATA", temp.path())
            .args(["--game", "cyberpunk-2077", "--json", "--state-dir"])
            .arg(&state)
            .args(args)
            .arg("--path")
            .arg(&game);
        command.output().expect("real CLI process")
    };
    let show = |args: &[&str]| {
        let mut command = main_bucket::command(env!("CARGO_BIN_EXE_modn"));
        command
            .env("APPDATA", temp.path())
            .env("MODN_APPDATA", temp.path())
            .args(["--json", "--state-dir"])
            .arg(&state)
            .args(args);
        command.output().expect("real CLI process")
    };

    let output = install(&["install", path, "--dry-run", "--fomod"]);
    assert!(!output.status.success());
    let error: Value = serde_json::from_slice(&output.stderr).expect("JSON error");
    assert_eq!(error["error"], "INVALID_ARGUMENTS", "{error}");
    assert!(
        error["message"]
            .as_str()
            .is_some_and(|message| message.contains(r#"more than one group named "Size""#)),
        "{error}"
    );

    let value: Value =
        serde_json::from_str(&success(&show(&["fomod", "show", path]))).expect("schema JSON");
    assert!(value["defaults"].is_null());
    assert!(
        value["defaults_error"]
            .as_str()
            .is_some_and(|message| message.contains(r#"more than one group named "Size""#)),
        "{value}"
    );
}
