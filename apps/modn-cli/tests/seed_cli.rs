//! `modn seed` and `modn serve`: a redistributable archive stays
//! installable from peers after its HTTP origin is gone.

#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/seed_fixture.rs"]
mod seed_fixture;

use catalog::error;
use seed_fixture::{archive, dht, downloads, error_code, Home};
use std::fs;
use std::time::{Duration, Instant};

const SIZE: usize = 256 * 1024;

#[test]
fn seeding_stays_off_until_the_owner_accepts_the_disclosure() {
    let net = dht();
    let scratch = tempfile::tempdir().expect("scratch");
    let (file, pin) = archive(scratch.path(), SIZE);
    let home = Home::new(&net, &pin);

    let listed = home.success(&["--json", "seed", "list"]);
    assert_eq!(listed["enabled"], false);
    let plan = home.success(&["--json", "install", "shared", "--dry-run"]);
    let peers = format!("peers by BLAKE3 {pin}");
    assert_eq!(
        plan["sources"].as_array().expect("sources").last(),
        Some(&peers.as_str().into())
    );
    let closed_plan = home.success(&["--json", "install", "private", "--dry-run"]);
    assert!(
        !closed_plan["sources"].to_string().contains("peers"),
        "{closed_plan}"
    );
    let serve = home.run(&["--json", "serve"]);
    assert!(!serve.status.success());
    assert_eq!(error_code(&serve), "SEEDING_DISABLED");

    let file_arg = file.to_string_lossy().into_owned();
    let unconfirmed = home.run(&["seed", "shared", "--file", &file_arg]);
    assert!(!unconfirmed.status.success());
    assert!(error(&unconfirmed).contains("Modn makes no claim of anonymity"));
    assert_eq!(home.success(&["--json", "seed", "list"])["enabled"], false);

    let closed = home.seed("private", &file);
    assert_eq!(error_code(&closed), "NOT_REDISTRIBUTABLE");
    assert!(!home.seeded_copy(&pin).exists());

    let seeded = home.seed("shared", &file);
    assert!(seeded.status.success(), "{}", error(&seeded));
    let listed = home.success(&["--json", "seed", "list"]);
    assert_eq!(listed["enabled"], true);
    assert_eq!(listed["seeds"][0]["blake3"], pin.as_str());

    let off = home.success(&["--json", "seed", "config", "--enabled", "false"]);
    assert_eq!(off["seed"]["enabled"], false);
    assert_eq!(
        error_code(&home.run(&["--json", "serve"])),
        "SEEDING_DISABLED"
    );
    let stopped = home.success(&["--json", "seed", "shared", "--stop"]);
    assert_eq!(stopped["stopped"][0]["blake3"], pin.as_str());
    assert!(!home.seeded_copy(&pin).exists());
}

#[test]
fn a_peer_serves_the_archive_after_its_origin_is_gone() {
    let net = dht();
    let scratch = tempfile::tempdir().expect("scratch");
    let (file, pin) = archive(scratch.path(), SIZE);
    let seeder_home = Home::new(&net, &pin);
    let seeded = seeder_home.seed("shared", &file);
    assert!(seeded.status.success(), "{}", error(&seeded));
    let downloader = Home::new(&net, &pin);

    let missing = downloader.run(&["--json", "install", "shared", "--yes"]);
    assert!(!missing.status.success());
    assert!(
        error(&missing).contains("no seeder announced this archive"),
        "{}",
        error(&missing)
    );

    let seeder = seeder_home.serve();
    let endpoint = seeder.endpoint();
    let report = downloader.success(&["--json", "install", "shared", "--yes"]);
    let attempts = downloads(&report);
    let last = attempts.last().expect("a download attempt");
    assert!(last.0.starts_with("peer "), "{attempts:?}");
    assert_eq!(last.1, "ok", "{attempts:?}");
    assert_eq!(downloader.managed(), 1);

    let stopped = seeder.stop();
    assert!(stopped.status.success(), "{}", error(&stopped));
    let again = seeder_home.serve();
    assert_eq!(again.endpoint(), endpoint);
    assert!(!seeder_home.profile().join("peer-secret.key").exists());
    let listed = seeder_home.success(&["--json", "seed", "list"]);
    assert!(listed["seeds"][0]["last_upload"].is_u64(), "{listed}");
}

#[test]
fn serve_prunes_expired_archives_before_it_announces() {
    let net = dht();
    let scratch = tempfile::tempdir().expect("scratch");
    let (file, pin) = archive(scratch.path(), SIZE);
    let home = Home::new(&net, &pin);
    let seeded = home.seed("shared", &file);
    assert!(seeded.status.success(), "{}", error(&seeded));
    let copy = home.seeded_copy(&pin);
    assert!(copy.exists());

    let list = home.profile().join("seed").join("seeds.json");
    let mut seeds: serde_json::Value =
        serde_json::from_slice(&fs::read(&list).expect("seeds")).expect("seeds JSON");
    seeds[0]["added"] = serde_json::json!(0);
    fs::write(&list, serde_json::to_vec_pretty(&seeds).expect("encode")).expect("write seeds");

    let seeder = home.serve();
    let archives = seeder.ready["archives"].as_array().expect("archives");
    assert!(archives.is_empty(), "{}", seeder.ready);
    assert!(!copy.exists(), "the expired copy was not pruned");
    let stopped = seeder.stop();
    assert!(stopped.status.success(), "{}", error(&stopped));
}

#[test]
fn a_corrupt_peer_is_skipped_for_the_next_seeder() {
    let net = dht();
    let scratch = tempfile::tempdir().expect("scratch");
    let (file, pin) = archive(scratch.path(), SIZE);
    let good_home = Home::new(&net, &pin);
    let bad_home = Home::new(&net, &pin);
    for home in [&good_home, &bad_home] {
        let seeded = home.seed("shared", &file);
        assert!(seeded.status.success(), "{}", error(&seeded));
    }
    let _good = good_home.serve();
    let _bad = bad_home.serve();
    let copy = bad_home.seeded_copy(&pin);
    let mut bytes = fs::read(&copy).expect("seeded copy");
    for byte in &mut bytes[SIZE / 2..SIZE / 2 + 4096] {
        *byte ^= 0xff;
    }
    fs::write(&copy, bytes).expect("corrupt the seeded copy");

    let downloader = Home::new(&net, &pin);
    let report = downloader.success(&["--json", "install", "shared", "--yes"]);
    let attempts = downloads(&report);
    let peers: Vec<_> = attempts
        .iter()
        .filter(|attempt| attempt.0.starts_with("peer "))
        .collect();
    let outcomes: Vec<&str> = peers.iter().map(|attempt| attempt.1.as_str()).collect();
    assert_eq!(outcomes, ["failed", "ok"], "{attempts:?}");
    assert_eq!(downloader.managed(), 1);
}

#[test]
fn the_upload_limit_slows_the_seeder() {
    let net = dht();
    let scratch = tempfile::tempdir().expect("scratch");
    let (file, pin) = archive(scratch.path(), SIZE);
    let seeder_home = Home::new(&net, &pin);
    let seeded = seeder_home.seed("shared", &file);
    assert!(seeded.status.success(), "{}", error(&seeded));
    let timed_install = || {
        let downloader = Home::new(&net, &pin);
        let started = Instant::now();
        downloader.success(&["--json", "install", "shared", "--yes"]);
        started.elapsed()
    };

    let seeder = seeder_home.serve();
    let unlimited = timed_install();
    seeder.stop();
    seeder_home.success(&["--json", "seed", "config", "--max-upload-rate", "32768"]);
    let _seeder = seeder_home.serve();
    let limited = timed_install();

    assert!(
        limited >= unlimited + Duration::from_secs(4),
        "unlimited {unlimited:?}, limited {limited:?}"
    );
}

#[test]
fn a_failed_seed_leaves_seeding_off_but_keeps_the_disclosure_accepted() {
    let net = dht();
    let scratch = tempfile::tempdir().expect("scratch");
    let (file, pin) = archive(scratch.path(), SIZE);
    let home = Home::new(&net, &pin);

    let early = home.run(&["--json", "seed", "config", "--enabled", "true"]);
    assert!(
        !early.status.success(),
        "seeding turned on before the disclosure"
    );

    let failed = home.run(&["--json", "seed", "nosuchmod", "--yes"]);
    assert!(!failed.status.success());
    assert_eq!(home.success(&["--json", "seed", "list"])["enabled"], false);

    let on = home.success(&["--json", "seed", "config", "--enabled", "true"]);
    assert_eq!(on["seed"]["enabled"], true);
    assert_eq!(on["seed"]["disclosure_accepted"], true);
    let off = home.success(&["--json", "seed", "config", "--enabled", "false"]);
    assert_eq!(off["seed"]["enabled"], false);
    let again = home.success(&["--json", "seed", "config", "--enabled", "true"]);
    assert_eq!(again["seed"]["enabled"], true);

    let seeded = home.seed("shared", &file);
    assert!(seeded.status.success(), "{}", error(&seeded));
}

#[test]
fn retain_days_zero_keeps_a_seeded_copy() {
    let net = dht();
    let scratch = tempfile::tempdir().expect("scratch");
    let (file, pin) = archive(scratch.path(), SIZE);
    let home = Home::new(&net, &pin);
    let seeded = home.seed("shared", &file);
    assert!(seeded.status.success(), "{}", error(&seeded));

    let config = home.success(&["--json", "seed", "config", "--retain-days", "0"]);
    assert!(config["seed"]["retain_days"].is_null(), "{config}");

    let list = home.profile().join("seed").join("seeds.json");
    let mut seeds: serde_json::Value =
        serde_json::from_slice(&fs::read(&list).expect("seeds")).expect("seeds JSON");
    seeds[0]["added"] = serde_json::json!(0);
    fs::write(&list, serde_json::to_vec_pretty(&seeds).expect("encode")).expect("write seeds");

    let listed = home.success(&["--json", "seed", "list"]);
    assert_eq!(listed["seeds"].as_array().expect("seeds").len(), 1);
    assert!(home.seeded_copy(&pin).exists());
}

#[test]
fn a_refresh_after_an_upload_keeps_serving_the_archive() {
    let net = dht();
    let scratch = tempfile::tempdir().expect("scratch");
    let (file, pin) = archive(scratch.path(), SIZE);
    let seeder_home = Home::new(&net, &pin);
    let seeded = seeder_home.seed("shared", &file);
    assert!(seeded.status.success(), "{}", error(&seeded));
    let seeder = seeder_home.serve_with_refresh(50);

    let first = Home::new(&net, &pin);
    first.success(&["--json", "install", "shared", "--yes"]);
    std::thread::sleep(Duration::from_millis(500));

    let second = Home::new(&net, &pin);
    let report = second.success(&["--json", "install", "shared", "--yes"]);
    let attempts = downloads(&report);
    let last = attempts.last().expect("a download attempt");
    assert_eq!(last.1, "ok", "{attempts:?}");

    let stopped = seeder.stop();
    assert!(stopped.status.success(), "{}", error(&stopped));
}
