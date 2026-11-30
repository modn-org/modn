use super::{LIMIT_BYTES, ROTATIONS, format_utc, logged_by_cli, path, record, redact};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

fn profile(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "modn-desktop-failure-log-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("profile");
    folder
}

#[test]
fn a_missing_profile_gets_no_log() {
    let folder = profile("missing");
    fs::remove_dir(&folder).expect("remove the empty profile");
    record(&folder, "BACKEND_FAILED", "doctor", "crashed");
    assert!(!folder.exists());
}

#[test]
fn an_entry_is_one_json_line_with_the_cli_fields() {
    let folder = profile("line");
    record(
        &folder,
        "BACKEND_TIMEOUT",
        "install",
        "Backend exceeded 60 seconds",
    );
    record(&folder, "BACKEND_FAILED", "doctor", "crashed");

    let text = fs::read_to_string(path(&folder)).expect("log");
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON line"))
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["source"], "desktop");
    assert_eq!(lines[0]["code"], "BACKEND_TIMEOUT");
    assert_eq!(lines[0]["operation"], "install");
    assert_eq!(lines[0]["details"], "Backend exceeded 60 seconds");
    assert!(
        lines[0]["time"]
            .as_str()
            .is_some_and(|time| time.ends_with('Z'))
    );
    let _ = fs::remove_dir_all(folder);
}

#[test]
fn secret_values_never_reach_the_log() {
    let redacted =
        redact("nxm://g/mods/1/files/2?key=SECRET1&expires=9 Token: SECRET2 password=\"SECRET3\"");
    assert!(
        !redacted.contains("SECRET1")
            && !redacted.contains("SECRET2")
            && !redacted.contains("SECRET3"),
        "{redacted}"
    );
    assert!(redacted.contains("expires=9"), "{redacted}");
    assert!(redacted.contains("password=\"[redacted]\""), "{redacted}");
    assert_eq!(redact("monkey=1 key=ü"), "monkey=1 key=[redacted]");
}

#[test]
fn auth_headers_quoted_values_and_json_keys_are_redacted() {
    for (text, secret) in [
        ("Authorization: Bearer AUTH1", "AUTH1"),
        ("authorization: basic AUTH2", "AUTH2"),
        ("Authorization: Bearer\tAUTH6", "AUTH6"),
        ("password='QUOTED3'", "QUOTED3"),
        ("{\"apikey\": \"JSON4\"}", "JSON4"),
        ("{\"token\":\"JSON5\"}", "JSON5"),
    ] {
        let redacted = redact(text);
        assert!(!redacted.contains(secret), "{text} -> {redacted}");
    }
    assert_eq!(
        redact("Authorization: Bearer AUTH1"),
        "Authorization: [redacted]"
    );
    assert_eq!(redact("password='QUOTED3'"), "password='[redacted]'");
    assert_eq!(
        redact("{\"apikey\": \"JSON4\"}"),
        "{\"apikey\": \"[redacted]\"}"
    );
}

#[test]
fn the_log_rotates_and_keeps_a_bounded_number_of_files() {
    let folder = profile("rotate");
    let details = "x".repeat(10_000);
    let per_file = usize::try_from(LIMIT_BYTES).expect("limit") / 10_000;
    for _ in 0..per_file * (ROTATIONS + 2) {
        record(&folder, "BACKEND_FAILED", "install", &details);
    }
    let mut names: Vec<String> = fs::read_dir(&folder)
        .expect("profile")
        .map(|file| {
            file.expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(names, ["log.1.txt", "log.2.txt", "log.3.txt", "log.txt"]);
    for name in &names {
        let size = fs::metadata(folder.join(name)).expect("size").len();
        assert!(size <= LIMIT_BYTES, "{name}: {size}");
    }
    let _ = fs::remove_dir_all(folder);
}

#[test]
fn failures_with_a_cli_envelope_are_left_to_the_cli() {
    assert!(logged_by_cli(
        "Backend refused (exit 1): \n{\"error\":\"PLAN_STALE\",\"message\":\"x\"}"
    ));
    assert!(!logged_by_cli("Backend exceeded 60 seconds"));
}

#[test]
fn times_are_utc_rfc3339() {
    assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z");
}
