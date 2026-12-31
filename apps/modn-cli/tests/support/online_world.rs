#![allow(
    dead_code,
    reason = "each integration test module uses a different subset of this world"
)]
use super::catalog::{error, Fixture};
use super::main_bucket;
use super::provider_site::Site;
use serde_json::{json, Value};
use std::fs;
use std::io::{Cursor, Write};
use std::process::Output;
use std::time::{Duration, SystemTime};
use zip::write::SimpleFileOptions;

pub const LOADER: &str = "Team-Loader-5.4.0";

pub struct World {
    pub fixture: Fixture,
    pub site: Site,
}

pub fn dotnet_library() -> Vec<u8> {
    let mut bytes = vec![0; 0x400];
    let fields: [(usize, &[u8]); 14] = [
        (0, b"MZ"),
        (0x3c, &[0x80]),
        (0x80, b"PE\0\0"),
        (0x86, &[1]),
        (0x94, &[0xf0]),
        (0x98, &[0x0b, 0x02]),
        (0xb9, &[0x20]),
        (0x104, &[16]),
        (0x178, &[0x10, 0x20, 0, 0, 72]),
        (0x195, &[0x20, 0, 0, 0, 0x02, 0, 0, 0, 0x02]),
        (0x210, &[72]),
        (0x218, &[0x80, 0x20]),
        (0x220, &[1]),
        (0x280, b"BSJB"),
    ];
    for (at, value) in fields {
        bytes[at..at + value.len()].copy_from_slice(value);
    }
    bytes
}

pub fn archive(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(bytes).expect("bytes");
    }
    zip.finish().expect("archive").into_inner()
}

pub fn answer_of(output: &Output) -> Value {
    assert!(output.status.success(), "{}", error(output));
    serde_json::from_slice(&output.stdout).expect("JSON")
}

impl World {
    pub fn new() -> Self {
        let fixture = Fixture::new();
        let module = fixture.modules.join("test-game");
        let manifest = module.join("module.json");
        let mut value: Value =
            serde_json::from_slice(&fs::read(&manifest).expect("module")).expect("JSON");
        value["providers"] = json!({"thunderstore": "valheim"});
        fs::write(&manifest, value.to_string()).expect("module");
        let policy = fs::read_to_string(module.join("main.lua")).expect("policy");
        let plugins = r#"string.sub(string.lower(suffix), -7) == ".plugin""#;
        let libraries = r#"string.sub(string.lower(suffix), -4) == ".dll""#;
        assert!(policy.contains(plugins));
        fs::write(module.join("main.lua"), policy.replace(plugins, libraries)).expect("policy");
        fixture.register();
        let world = Self {
            fixture,
            site: Site::new(),
        };
        world.publish("Boats", "1.2.0", &[LOADER], &dotnet_library());
        world.publish("Loader", "5.4.0", &[], &dotnet_library());
        world
    }

    pub fn publish(&self, name: &str, version: &str, needs: &[&str], library: &[u8]) {
        let file = format!("package/plugins/{name}.dll");
        self.serve(name, version, needs, &archive(&[(&file, library.to_vec())]));
    }

    pub fn serve(&self, name: &str, version: &str, needs: &[&str], archive: &[u8]) {
        self.site.json(
            &format!("/thunderstore.io/api/cyberstorm/listing/valheim/Team/{name}/"),
            &json!({
                "categories": [], "description": "Text.", "download_count": 1,
                "icon_url": null, "is_deprecated": false, "is_nsfw": false,
                "last_updated": "2026-10-28T15:59:56.112484Z", "name": name,
                "namespace": "Team", "rating_count": 1, "latest_version_number": version,
            }),
        );
        self.site.json(
            &format!("/thunderstore.io/api/cyberstorm/package/Team/{name}/versions/"),
            &json!([{"version_number": version, "datetime_created": "2026-10-28T15:59:55.57Z"}]),
        );
        self.site.json(
            &format!("/thunderstore.io/api/experimental/package/Team/{name}/{version}/"),
            &json!({
                "namespace": "Team", "name": name, "version_number": version,
                "download_url": format!("https://thunderstore.io/package/download/Team/{name}/{version}/"),
                "dependencies": needs, "is_active": true,
            }),
        );
        self.site
            .set(&download(name, version), 200, archive.to_vec());
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.run_as(&["--json"], args)
    }

    pub fn text(&self, args: &[&str]) -> String {
        let output = self.run_as(&[], args);
        assert!(output.status.success(), "{}", error(&output));
        String::from_utf8(output.stdout).expect("UTF-8")
    }

    fn run_as(&self, format: &[&str], args: &[&str]) -> Output {
        main_bucket::command(env!("CARGO_BIN_EXE_modn"))
            .arg("--state-dir")
            .arg(&self.fixture.state)
            .args(["--game", "test-game"])
            .args(format)
            .args(args)
            .env("MODN_GAME_MODULES_DIR", &self.fixture.modules)
            .env("MODN_TEST_PROVIDER_SERVER", &self.site.address)
            .output()
            .expect("run CLI")
    }

    pub fn install(&self, args: &[&str]) -> Output {
        let command: Vec<&str> = ["online", "install"]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        self.run(&command)
    }

    pub fn refused(&self, args: &[&str], code: &str, text: &str) {
        let output = self.run(args);
        assert!(!output.status.success(), "{args:?} was accepted");
        let error = error(&output);
        assert!(error.contains(code) && error.contains(text), "{error}");
    }

    pub fn forget_answers(&self) {
        fs::remove_dir_all(self.fixture.state.join("cache/providers")).expect("old answers");
    }

    pub fn age_answers(&self) {
        let answers = self
            .fixture
            .state
            .join("cache/providers/thunderstore/answers");
        let old = SystemTime::now() - Duration::from_secs(2 * 60 * 60);
        for entry in fs::read_dir(&answers).expect("stored answers") {
            let path = entry.expect("entry").path();
            let file = fs::File::options().write(true).open(path).expect("answer");
            file.set_modified(old).expect("age");
        }
    }

    pub fn file(&self, name: &str) -> Vec<u8> {
        fs::read(self.fixture.game.join(format!("addons/{name}.dll"))).expect("library")
    }

    pub fn has(&self, name: &str) -> bool {
        self.fixture
            .game
            .join(format!("addons/{name}.dll"))
            .exists()
    }

    pub fn installed(&self) -> usize {
        let listed = answer_of(&self.run(&["list"]));
        listed.as_array().expect("packages").len()
    }

    pub fn downloads(&self) -> usize {
        let requests = self.site.requests();
        let downloads = requests
            .iter()
            .filter(|head| head[0].contains("/download/"));
        downloads.count()
    }
}

pub fn download(name: &str, version: &str) -> String {
    format!("/thunderstore.io/package/download/Team/{name}/{version}/")
}
