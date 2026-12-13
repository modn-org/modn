#[path = "support/main_bucket.rs"]
mod main_bucket;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output};

fn cli(data: &Path, args: &[&str]) -> Output {
    Command::new(main_bucket::modn_binary())
        .env("LOCALAPPDATA", data)
        .env("APPDATA", data.join("appdata"))
        .env("MODN_APPDATA", data.join("modn-appdata"))
        .env_remove("MODN_GAME_MODULES_DIR")
        .args(args)
        .output()
        .expect("CLI")
}

fn success(output: &Output) -> serde_json::Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("JSON")
}

#[test]
fn list_json_surfaces_recorded_nexus_provenance_only() {
    let temp = tempfile::tempdir().expect("tempdir");
    main_bucket::seed(temp.path());
    let example = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/game-modules/skyrim-special-edition");
    let source = temp.path().join("skyrim-module");
    fs::create_dir(&source).expect("module directory");
    fs::copy(example.join("module.json"), source.join("module.json")).expect("module json");
    fs::copy(example.join("module.lua"), source.join("module.lua")).expect("module lua");
    success(&cli(
        temp.path(),
        &[
            "--json",
            "module",
            "register",
            source.to_str().expect("module path"),
            "--trust",
        ],
    ));
    let game = temp.path().join("game");
    fs::create_dir_all(game.join("Data")).expect("game data");
    fs::write(game.join("SkyrimSE.exe"), b"synthetic marker").expect("game marker");
    success(&cli(
        temp.path(),
        &[
            "--json",
            "game",
            "add",
            "skyrim-special-edition",
            "--path",
            game.to_str().expect("game path"),
        ],
    ));
    let archive = temp.path().join("nexusmod.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).expect("archive"));
    zip.start_file("Data/Example.esp", zip::write::SimpleFileOptions::default())
        .expect("archive entry");
    zip.write_all(b"synthetic plugin").expect("archive bytes");
    zip.finish().expect("archive");
    let installed = success(&cli(
        temp.path(),
        &[
            "--json",
            "install",
            archive.to_str().expect("archive path"),
            "--yes",
        ],
    ));
    let package_id = installed["id"].as_str().expect("package id");

    let listed = success(&cli(temp.path(), &["--json", "list"]));
    let entries = listed.as_array().expect("package array");
    assert_eq!(entries.len(), 1);
    assert!(entries[0].get("nexus").is_none(), "{}", entries[0]);

    let database_path = temp.path().join("modn/state.sqlite");
    let database = rusqlite::Connection::open(&database_path).expect("state database");
    let version: i64 = database
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .expect("schema version");
    assert_eq!(version, 10);
    database
        .execute(
            "INSERT INTO nexus_provenance
                 (package_id, game_domain, mod_id, file_id, file_name,
                  upstream_name, upstream_version)
             VALUES (?1, 'skyrimspecialedition', 1234, 5678, 'nexusmod.zip',
                     'Example Mod', '1.2.3')",
            rusqlite::params![package_id],
        )
        .expect("seed provenance");
    drop(database);

    let listed = success(&cli(temp.path(), &["--json", "list"]));
    let entries = listed.as_array().expect("package array");
    assert_eq!(entries.len(), 1);
    let nexus = &entries[0]["nexus"];
    assert_eq!(nexus["game_domain"], "skyrimspecialedition");
    assert_eq!(nexus["mod_id"], 1234);
    assert_eq!(nexus["file_id"], 5678);
    assert_eq!(nexus["file_name"], "nexusmod.zip");
    assert_eq!(nexus["upstream_name"], "Example Mod");
    assert_eq!(nexus["upstream_version"], "1.2.3");
    assert!(entries[0].get("catalog").is_none() || entries[0]["catalog"].is_null());

    success(&cli(
        temp.path(),
        &["--json", "uninstall", package_id, "--yes"],
    ));
    let database = rusqlite::Connection::open(&database_path).expect("state database");
    let remaining: i64 = database
        .query_row("SELECT COUNT(*) FROM nexus_provenance", [], |row| {
            row.get(0)
        })
        .expect("provenance count");
    assert_eq!(remaining, 0);
}
