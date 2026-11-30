use super::*;
use minisign::KeyPair;
use modn_core::buckets::{CatalogHost, CatalogRecord, RECORD_LIFETIME};
use modn_core::error::{code_of, ErrorCode};
use std::time::SystemTime;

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

fn record(author: &Author, signed_at: SystemTime) -> CatalogRecord {
    let hosts = [CatalogHost::zip(
        "https://catalog.example.test/catalog.zip".to_owned(),
    )];
    CatalogRecord::sign(&author.seed, DIGEST, &hosts, signed_at).expect("sign")
}

fn testnet() -> mainline::Testnet {
    mainline::Testnet::builder(10).build().expect("testnet")
}

fn client(testnet: &mainline::Testnet) -> CatalogDht {
    CatalogDht::with_bootstrap(Some(testnet.bootstrap.clone())).expect("client")
}

#[test]
fn a_published_record_resolves_from_another_node() {
    let testnet = testnet();
    let stranger = author();
    let author = author();
    let record = record(&author, SystemTime::now());

    client(&testnet)
        .publish(&author.key, record.bytes())
        .expect("publish");
    let resolved = client(&testnet).resolve(&author.key).expect("resolve");

    assert_eq!(resolved.as_deref(), Some(record.bytes()));
    let missing = client(&testnet).resolve(&stranger.key).expect("lookup");
    assert!(missing.is_none());
}

#[test]
fn a_second_node_republishes_the_record_unchanged() {
    let first = testnet();
    let second = testnet();
    let author = author();
    let record = record(&author, SystemTime::now());
    client(&first)
        .publish(&author.key, record.bytes())
        .expect("publish");
    let held = client(&first)
        .resolve(&author.key)
        .expect("resolve")
        .expect("record");

    client(&second)
        .publish(&author.key, &held)
        .expect("republish");
    let resolved = client(&second)
        .resolve(&author.key)
        .expect("resolve")
        .expect("record");

    assert_eq!(resolved, record.bytes());
}

#[test]
fn an_expired_record_on_the_dht_is_refused() {
    let testnet = testnet();
    let author = author();
    let old = record(&author, SystemTime::now() - RECORD_LIFETIME - DAY);
    client(&testnet)
        .publish(&author.key, old.bytes())
        .expect("publish");

    let held = client(&testnet)
        .resolve(&author.key)
        .expect("resolve")
        .expect("record");
    let error = CatalogRecord::verify(&held, &author.key, SystemTime::now()).expect_err("expired");

    assert_eq!(code_of(&error), Some(ErrorCode::CatalogRecordInvalid));
    assert!(format!("{error:#}").contains("expired"), "{error:#}");
}
