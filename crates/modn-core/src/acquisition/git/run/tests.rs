use super::*;

#[test]
fn kept_text_skips_a_split_character_at_the_start() {
    let mut bytes = vec![0x80, 0x80];
    bytes.extend_from_slice("remote: done".as_bytes());
    assert_eq!(kept_text(&bytes), "remote: done");
}

#[test]
fn kept_text_never_exceeds_the_limit() {
    let bytes = vec![0xff; OUTPUT_TAIL_LIMIT];
    assert!(kept_text(&bytes).len() <= OUTPUT_TAIL_LIMIT);
}
