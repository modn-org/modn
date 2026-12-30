#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;

use catalog::{error, Fixture};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Output;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-online-fixture-image";
const PIN: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const LISTING: &str =
    "/thunderstore.io/api/cyberstorm/listing/valheim/?page=1&ordering=last-updated&deprecated=false&nsfw=false";
const DETAIL: &str = "/thunderstore.io/api/cyberstorm/listing/valheim/Team/Boats/";
const VERSIONS: &str = "/thunderstore.io/api/cyberstorm/package/Team/Boats/versions/";
const ICON: &str = "https://ccdn.thunderstore.io/live/repository/icons/Team-Boats-1.2.0.png";

type Answers = Arc<Mutex<BTreeMap<String, (u16, Vec<u8>)>>>;

// A local server that has every provider host as the first part of its paths.
struct Site {
    address: String,
    answers: Answers,
    requests: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Site {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
        let site = Self {
            address: format!("http://{}", listener.local_addr().expect("address")),
            answers: Arc::default(),
            requests: Arc::default(),
        };
        let (answers, requests) = (Arc::clone(&site.answers), Arc::clone(&site.requests));
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &answers, &requests);
            }
        });
        site
    }

    fn set(&self, path: &str, status: u16, body: Vec<u8>) {
        let mut answers = self.answers.lock().expect("answers");
        answers.insert(path.to_owned(), (status, body));
    }

    fn json(&self, path: &str, value: &Value) {
        self.set(path, 200, value.to_string().into_bytes());
    }

    fn requests(&self) -> Vec<Vec<String>> {
        self.requests.lock().expect("requests").clone()
    }
}

fn answer(stream: TcpStream, answers: &Answers, requests: &Mutex<Vec<Vec<String>>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut head = Vec::new();
    for line in BufReader::new(&stream).lines() {
        match line {
            Ok(line) if !line.is_empty() => head.push(line),
            _ => break,
        }
    }
    let Some(path) = head.first().and_then(|line| line.split(' ').nth(1)) else {
        return;
    };
    let (status, body) = answers
        .lock()
        .expect("answers")
        .get(path)
        .cloned()
        .unwrap_or((404, b"{}".to_vec()));
    requests.lock().expect("requests").push(head);
    let mut stream = &stream;
    let _ = write!(
        stream,
        "HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(&body);
}

fn item(name: &str) -> Value {
    json!({
        "categories": [{"id": "17", "name": "Mods", "slug": "mods"}],
        "description": "Boats that turn.",
        "download_count": 4200,
        "icon_url": ICON,
        "is_deprecated": false,
        "is_nsfw": false,
        "last_updated": "2026-10-28T15:59:56.112484Z",
        "name": name,
        "namespace": "Team",
        "rating_count": -1,
    })
}

fn listing(items: &[Value]) -> Value {
    json!({"count": items.len(), "next": null, "previous": null, "results": items})
}

// A game whose module names the Valheim community.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    let manifest = fixture.modules.join("test-game/module.json");
    let mut module: Value =
        serde_json::from_slice(&fs::read(&manifest).expect("module")).expect("JSON");
    module["providers"] = json!({"thunderstore": "valheim"});
    fs::write(&manifest, module.to_string()).expect("module");
    fixture
}

fn online(fixture: &Fixture, server: &str, args: &[&str]) -> Output {
    main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .arg("--state-dir")
        .arg(&fixture.state)
        .args(["--json", "--game", "test-game", "online"])
        .args(args)
        .env("MODN_GAME_MODULES_DIR", &fixture.modules)
        .env("MODN_TEST_PROVIDER_SERVER", server)
        .output()
        .expect("run CLI")
}

fn answer_of(output: &Output) -> Value {
    assert!(output.status.success(), "{}", error(output));
    serde_json::from_slice(&output.stdout).expect("JSON")
}

#[test]
fn a_search_names_the_site_and_points_to_the_bucket_release() {
    let fixture = fixture();
    fixture.bucket_with(
        "harbor",
        "test-game",
        "better-boats",
        PIN,
        &[],
        json!({"homepage": "https://thunderstore.io/c/valheim/p/Team/Boats/"}),
    );
    let site = Site::new();
    site.json(LISTING, &listing(&[item("Boats"), item("Rafts")]));

    let found = answer_of(&online(&fixture, &site.address, &["search"]));
    assert_eq!(found["provider"]["name"], "Thunderstore");
    assert_eq!(found["community"], "valheim");
    assert_eq!(found["notice"], "Not reviewed by Modn");
    assert_eq!(found["stale_seconds"], Value::Null);
    assert_eq!(found["total"], 2);
    let entry = &found["entries"][0];
    assert_eq!(entry["package"], "Team/Boats");
    assert_eq!(entry["downloads"], 4200);
    assert_eq!(entry["rating"], Value::Null);
    assert_eq!(
        entry["catalog"],
        json!({"bucket": "harbor", "mod": "better-boats", "name": "Fixture"})
    );
    assert_eq!(found["entries"][1]["catalog"], Value::Null);

    let requests = site.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    let agent = format!("user-agent: modn/{}", env!("CARGO_PKG_VERSION"));
    let mut names: Vec<String> = Vec::new();
    for header in &requests[0][1..] {
        let header = header.to_lowercase();
        if header.starts_with("user-agent:") {
            assert_eq!(header, agent);
        }
        names.push(header.split(':').next().unwrap_or_default().to_owned());
    }
    names.sort();
    assert_eq!(names, ["accept", "accept-encoding", "host", "user-agent"]);

    answer_of(&online(&fixture, &site.address, &["search"]));
    assert_eq!(site.requests().len(), 1, "a fresh answer needs no request");
}

#[test]
fn a_search_sends_its_options_and_an_older_answer_has_its_age() {
    let fixture = fixture();
    let site = Site::new();
    let path = "/thunderstore.io/api/cyberstorm/listing/valheim/?page=2&ordering=most-downloaded&deprecated=true&nsfw=true&q=big%20boats&included_categories=17&included_categories=24";
    let mut old = item("Boats");
    old["is_deprecated"] = json!(true);
    site.json(path, &listing(&[old]));
    let args = [
        "search",
        "big boats",
        "--category",
        "17",
        "--category",
        "24",
        "--sort",
        "downloads",
        "--page",
        "2",
        "--deprecated",
        "--adult",
    ];
    let found = answer_of(&online(&fixture, &site.address, &args));
    assert_eq!(found["page"], 2);
    assert_eq!(found["entries"][0]["deprecated"], true);

    let answers = fixture.state.join("cache/providers/thunderstore/answers");
    let mut aged = 0;
    for entry in fs::read_dir(&answers).expect("stored answers") {
        let file = fs::File::options()
            .write(true)
            .open(entry.expect("entry").path())
            .expect("answer");
        let hour = Duration::from_secs(60 * 60);
        file.set_modified(std::time::SystemTime::now() - hour)
            .expect("age");
        aged += 1;
    }
    assert_eq!(aged, 1);
    site.set(path, 503, Vec::new());
    let found = answer_of(&online(&fixture, &site.address, &args));
    assert!(found["stale_seconds"].as_u64() >= Some(3600), "{found}");
    assert_eq!(found["entries"].as_array().map(Vec::len), Some(1));
}

#[test]
fn details_and_categories_come_from_the_site() {
    let fixture = fixture();
    let site = Site::new();
    let mut detail = item("Boats");
    detail["latest_version_number"] = json!("1.2.0");
    site.json(DETAIL, &detail);
    site.json(
        VERSIONS,
        &json!([
            {"version_number": "1.1.0", "datetime_created": "2025-02-14T18:07:34Z"},
            {"version_number": "1.2.0", "datetime_created": "2026-10-28T15:59:55.57Z"},
        ]),
    );
    site.json(
        "/thunderstore.io/api/cyberstorm/community/valheim/filters/",
        &json!({"package_categories": [{"id": "17", "name": "Mods"}]}),
    );
    let shown = answer_of(&online(&fixture, &site.address, &["show", "Team/Boats"]));
    assert_eq!(shown["entry"]["version"], "1.2.0");
    assert_eq!(shown["versions"][0]["version"], "1.2.0");
    assert_eq!(shown["versions"][1]["released_on"], "2025-02-14");
    let listed = answer_of(&online(&fixture, &site.address, &["categories"]));
    assert_eq!(listed["categories"], json!([{"id": "17", "name": "Mods"}]));

    for (args, code) in [
        (["show", "Team/Nothing"], "MOD_NOT_FOUND"),
        (["show", "../Boats"], "INVALID_ARGUMENTS"),
        (["search", "--page=0"], "INVALID_ARGUMENTS"),
        (["search", "--category=mods"], "INVALID_ARGUMENTS"),
    ] {
        let output = online(&fixture, &site.address, &args);
        assert!(!output.status.success());
        assert!(error(&output).contains(code), "{}", error(&output));
    }
}

#[test]
fn an_answer_that_modn_cannot_read_has_its_own_code() {
    let fixture = fixture();
    let site = Site::new();
    site.set(LISTING, 200, b"<html>".to_vec());
    let output = online(&fixture, &site.address, &["search"]);
    assert!(!output.status.success());
    let refused = error(&output);
    assert!(refused.contains("PROVIDER_ANSWER_INVALID"), "{refused}");
}

#[test]
fn images_come_from_the_hosts_of_the_site_only() {
    let fixture = fixture();
    let site = Site::new();
    let icon = "/ccdn.thunderstore.io/live/repository/icons/Team-Boats-1.2.0.png";
    site.set(icon, 200, PNG.to_vec());
    let other = "https://example.com/boats.png";
    let answer = answer_of(&online(&fixture, &site.address, &["images", ICON, other]));
    let images = answer["images"].as_array().expect("images");
    assert_eq!(images[0]["type"], "image/png");
    assert_eq!(images[0]["error"], Value::Null);
    let path = images[0]["path"].as_str().expect("path");
    assert_eq!(fs::read(path).expect("image"), PNG);
    assert_eq!(images[1]["error"]["code"], "PROVIDER_UNAVAILABLE");
    assert_eq!(site.requests().len(), 1);

    let many = vec![ICON; 51];
    let args: Vec<&str> = ["images"].into_iter().chain(many).collect();
    let output = online(&fixture, &site.address, &args);
    assert!(error(&output).contains("INVALID_ARGUMENTS"));
}

#[test]
fn a_game_without_a_site_makes_no_request() {
    let fixture = fixture();
    let site = Site::new();
    let source = answer_of(&online(&fixture, &site.address, &["source"]));
    assert_eq!(source["provider"]["id"], "thunderstore");

    let plain = Fixture::new();
    let source = answer_of(&online(&plain, &site.address, &["source"]));
    assert_eq!(source, json!({"game": "test-game", "provider": null}));
    let output = online(&plain, &site.address, &["search"]);
    assert!(!output.status.success());
    assert!(error(&output).contains("PROVIDER_UNSUPPORTED"));
    assert!(site.requests().is_empty());
}
