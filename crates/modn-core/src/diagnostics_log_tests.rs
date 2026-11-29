use super::{append, format_utc, path, redact, LogEntry, LIMIT_BYTES, ROTATIONS};
use std::fs;

#[test]
fn an_entry_is_one_json_line() {
    let profile = tempfile::tempdir().expect("profile");
    let entry = LogEntry::now("cli", "PLAN_STALE", "install", "the plan changed");
    append(profile.path(), &entry).expect("append");
    append(profile.path(), &entry).expect("append again");

    let text = fs::read_to_string(path(profile.path())).expect("log");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    let decoded: LogEntry = serde_json::from_str(lines[0]).expect("JSON line");
    assert_eq!(decoded, entry);
}

#[test]
fn secret_values_never_reach_the_log() {
    let text = "nxm://game/mods/1/files/2?key=SECRET1&expires=9 apikey: SECRET2 Token=SECRET3, password=\"SECRET4\"";
    let redacted = redact(text);
    for secret in ["SECRET1", "SECRET2", "SECRET3", "SECRET4"] {
        assert!(!redacted.contains(secret), "{redacted}");
    }
    assert!(redacted.contains("expires=9"), "{redacted}");
    assert!(redacted.contains("password=\"[redacted]\""), "{redacted}");
    assert_eq!(
        redact("monkey=1 keyboard: ok é key=ü"),
        "monkey=1 keyboard: ok é key=[redacted]"
    );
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
    let profile = tempfile::tempdir().expect("profile");
    let entry = LogEntry::now("cli", "INSTALL_FAILED", "install", &"x".repeat(10_000));
    let per_file = usize::try_from(LIMIT_BYTES).expect("limit") / 10_000;
    for _ in 0..per_file * (ROTATIONS + 2) {
        append(profile.path(), &entry).expect("append");
    }
    let mut names: Vec<String> = fs::read_dir(profile.path())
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
        let size = fs::metadata(profile.path().join(name)).expect("size").len();
        assert!(size <= LIMIT_BYTES, "{name}: {size}");
    }
}

#[test]
fn long_details_are_truncated() {
    let entry = LogEntry::now("cli", "X", "install", &"é".repeat(20_000));
    assert!(entry.details.len() < 17 * 1024);
    assert!(entry.details.ends_with("[truncated]"));
}

#[test]
fn times_are_utc_rfc3339() {
    assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_utc(1_795_874_400), "2026-11-28T14:00:00Z");
    assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z");
}

#[test]
fn a_missing_profile_gets_no_log() {
    let temp = tempfile::tempdir().expect("temporary folder");
    let profile = temp.path().join("state");
    let entry = LogEntry::now("cli", "IO_ERROR", "asset", "truncated");
    append(&profile, &entry).expect("append");
    assert!(!profile.exists());
}
