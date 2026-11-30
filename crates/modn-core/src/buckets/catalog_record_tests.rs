use super::*;
use crate::error::code_of;
use minisign::KeyPair;

const DIGEST: &str = "blake3:00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const DAY: Duration = Duration::from_secs(86_400);

struct Author {
    seed: [u8; 32],
    key: CatalogPublicKey,
}

fn author() -> Author {
    let pair = KeyPair::generate_unencrypted_keypair().expect("key");
    let mut seed = [0; 32];
    seed.copy_from_slice(&pair.sk.to_bytes()[62..94]);
    let key = CatalogPublicKey::parse(&pair.pk.to_box().expect("box").to_string()).expect("key");
    Author { seed, key }
}

fn hosts() -> Vec<CatalogHost> {
    vec![
        CatalogHost::zip("https://new.example.test/catalog.zip".to_owned()),
        CatalogHost::git(
            "https://git.example.test/catalog.git".to_owned(),
            "main".to_owned(),
        ),
    ]
}

#[test]
fn a_signed_record_verifies_against_its_key_and_keeps_its_hosts() {
    let author = author();
    let now = SystemTime::now();
    let record = CatalogRecord::sign(&author.seed, DIGEST, &hosts(), now).expect("sign");

    let verified = CatalogRecord::verify(record.bytes(), &author.key, now).expect("verify");

    assert_eq!(verified.digest(), DIGEST);
    assert_eq!(verified.origins(), hosts().as_slice());
    assert_eq!(verified.bytes(), record.bytes());
}

#[test]
fn a_record_that_another_key_signed_is_refused() {
    let forger = author();
    let author = author();
    let now = SystemTime::now();
    let forged = CatalogRecord::sign(&forger.seed, DIGEST, &hosts(), now).expect("sign");

    let error = CatalogRecord::verify(forged.bytes(), &author.key, now).expect_err("forged");

    assert_eq!(code_of(&error), Some(ErrorCode::CatalogRecordInvalid));
    assert!(format!("{error:#}").contains("another key"), "{error:#}");
}

#[test]
fn a_record_with_a_changed_byte_fails_its_signature() {
    let author = author();
    let now = SystemTime::now();
    let record = CatalogRecord::sign(&author.seed, DIGEST, &hosts(), now).expect("sign");
    let mut forged = record.bytes().to_vec();
    let last = forged.len() - 1;
    forged[last] ^= 1;

    let error = CatalogRecord::verify(&forged, &author.key, now).expect_err("tampered");

    assert!(format!("{error:#}").contains("signature"), "{error:#}");
    assert_eq!(code_of(&error), Some(ErrorCode::CatalogRecordInvalid));
}

#[test]
fn a_record_expires_after_its_lifetime() {
    let author = author();
    let signed = SystemTime::now() - RECORD_LIFETIME - DAY;
    let record = CatalogRecord::sign(&author.seed, DIGEST, &hosts(), signed).expect("sign");

    let error =
        CatalogRecord::verify(record.bytes(), &author.key, SystemTime::now()).expect_err("old");
    let fresh = CatalogRecord::verify(record.bytes(), &author.key, signed + DAY);

    assert!(format!("{error:#}").contains("expired"), "{error:#}");
    assert!(fresh.is_ok());
}

#[test]
fn a_record_from_the_future_is_refused() {
    let author = author();
    let now = SystemTime::now();
    let record = CatalogRecord::sign(&author.seed, DIGEST, &hosts(), now + DAY).expect("sign");

    let error = CatalogRecord::verify(record.bytes(), &author.key, now).expect_err("future");

    assert!(format!("{error:#}").contains("future"), "{error:#}");
}

#[test]
fn a_record_with_an_invalid_fallback_host_is_refused() {
    let author = author();
    let now = SystemTime::now();
    let option_like = vec![
        CatalogHost::zip("https://primary.example.test/catalog.zip".to_owned()),
        CatalogHost::git(
            "https://mirror.example.test/catalog.git".to_owned(),
            "-upload-pack".to_owned(),
        ),
    ];
    let record = CatalogRecord::sign(&author.seed, DIGEST, &option_like, now).expect("sign");
    let error = CatalogRecord::verify(record.bytes(), &author.key, now)
        .expect_err("an option-like Git revision is invalid");
    assert_eq!(code_of(&error), Some(ErrorCode::CatalogRecordInvalid));
    assert!(
        format!("{error:#}").contains("invalid Git catalog remote or revision"),
        "{error:#}"
    );

    let insecure = vec![
        CatalogHost::zip("https://primary.example.test/catalog.zip".to_owned()),
        CatalogHost::zip("http://mirror.example.test/catalog.zip".to_owned()),
    ];
    let record = CatalogRecord::sign(&author.seed, DIGEST, &insecure, now).expect("sign");
    let error = CatalogRecord::verify(record.bytes(), &author.key, now)
        .expect_err("a plain HTTP mirror is invalid");
    assert_eq!(code_of(&error), Some(ErrorCode::CatalogRecordInvalid));
    assert!(
        format!("{error:#}").contains("must use https://"),
        "{error:#}"
    );
}

#[test]
fn a_record_needs_a_valid_digest_and_one_to_eight_hosts() {
    let author = author();
    let now = SystemTime::now();
    let many = vec![CatalogHost::zip("https://h.example.test/c.zip".to_owned()); 9];

    assert!(CatalogRecord::sign(&author.seed, "blake3:00", &hosts(), now).is_err());
    assert!(CatalogRecord::sign(&author.seed, DIGEST, &[], now).is_err());
    assert!(CatalogRecord::sign(&author.seed, DIGEST, &many, now).is_err());
}
