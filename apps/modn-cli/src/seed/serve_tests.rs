use super::*;
use serde_json::json;

const PIN: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const OTHER: &str = "11112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn archive(pin: &str, last_upload: Option<u64>) -> SeededArchive {
    serde_json::from_value(json!({
        "reference": "main/test-game/shared",
        "version": "1.0",
        "blake3": pin,
        "size": 7,
        "added": 10,
        "last_upload": last_upload,
    }))
    .expect("archive")
}

#[test]
fn a_new_pin_is_added_and_a_gone_pin_is_withdrawn() {
    let first = archive(PIN, None);

    let opening = plan(std::iter::empty::<&str>(), std::slice::from_ref(&first));

    assert_eq!(opening.added, vec![first]);
    assert!(opening.removed.is_empty());

    let second = archive(OTHER, None);
    let change = plan([PIN].into_iter(), std::slice::from_ref(&second));

    assert_eq!(change.added, vec![second]);
    assert_eq!(change.removed, vec![PIN.to_owned()]);
}

#[test]
fn an_upload_does_not_reload_or_withdraw_a_pin() {
    let after = archive(PIN, Some(20));

    let change = plan([PIN].into_iter(), &[after]);

    assert_eq!(change, Refresh::default());
}

#[test]
fn an_unchanged_list_keeps_every_pin() {
    let archives = [archive(PIN, Some(5)), archive(OTHER, None)];

    let change = plan([PIN, OTHER].into_iter(), &archives);

    assert_eq!(change, Refresh::default());
}
