use super::*;
use crate::local_dht::{LocalDht, Lost, DEAD_NODE, NODES};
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

fn client(dht: &LocalDht) -> CatalogDht {
    CatalogDht::with_bootstrap(Some(dht.addresses())).expect("client")
}

#[test]
fn a_published_record_resolves_from_another_node() {
    let dht = LocalDht::start();
    let stranger = author();
    let author = author();
    let record = record(&author, SystemTime::now());

    client(&dht)
        .publish(&author.key, record.bytes())
        .expect("publish");
    let resolved = client(&dht).resolve(&author.key).expect("resolve");

    assert_eq!(resolved.as_deref(), Some(record.bytes()));
    let missing = client(&dht).resolve(&stranger.key).expect("lookup");
    assert!(missing.is_none());
}

#[test]
fn the_local_dht_never_hands_out_a_client() {
    let dht = LocalDht::start();
    let author = author();
    let record = record(&author, SystemTime::now());

    client(&dht)
        .publish(&author.key, record.bytes())
        .expect("publish");

    let nodes = dht.addresses();
    let known = dht.known_to_nodes();
    assert!(!known.is_empty());
    assert!(
        known.iter().all(|address| nodes.contains(address)),
        "{known:?}"
    );
}

fn published_despite(lost: Lost) {
    let dht = LocalDht::start();
    let author = author();
    let record = record(&author, SystemTime::now());

    dht.lose_next(lost, 0..NODES);
    client(&dht)
        .publish(&author.key, record.bytes())
        .expect("publish");

    assert!(dht.a_node_lost_all());
    let resolved = client(&dht).resolve(&author.key).expect("resolve");
    assert_eq!(resolved.as_deref(), Some(record.bytes()));
}

#[test]
fn a_lost_store_is_repeated() {
    published_despite(Lost::Store);
}

#[test]
fn a_lost_read_does_not_stop_a_publish() {
    published_despite(Lost::Lookup);
}

#[test]
fn a_lost_lookup_does_not_hide_a_record() {
    let dht = LocalDht::start();
    let author = author();
    let record = record(&author, SystemTime::now());
    client(&dht)
        .publish(&author.key, record.bytes())
        .expect("publish");

    dht.lose_next(Lost::Lookup, 0..NODES);
    let resolved = client(&dht).resolve(&author.key).expect("resolve");

    assert_eq!(resolved.as_deref(), Some(record.bytes()));
}

#[test]
fn a_dht_that_never_answers_is_an_error() {
    let author = author();
    let record = record(&author, SystemTime::now());
    let client = CatalogDht::with_bootstrap(Some(vec![DEAD_NODE.to_owned()])).expect("client");

    let error = client
        .publish(&author.key, record.bytes())
        .expect_err("no node stored the record");

    assert!(
        error
            .to_string()
            .contains("the DHT did not store the record"),
        "{error:#}"
    );
}

#[test]
fn a_second_node_republishes_the_record_unchanged() {
    let first = LocalDht::start();
    let second = LocalDht::start();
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
    let dht = LocalDht::start();
    let author = author();
    let old = record(&author, SystemTime::now() - RECORD_LIFETIME - DAY);
    client(&dht)
        .publish(&author.key, old.bytes())
        .expect("publish");

    let held = client(&dht)
        .resolve(&author.key)
        .expect("resolve")
        .expect("record");
    let error = CatalogRecord::verify(&held, &author.key, SystemTime::now()).expect_err("expired");

    assert_eq!(code_of(&error), Some(ErrorCode::CatalogRecordInvalid));
    assert!(format!("{error:#}").contains("expired"), "{error:#}");
}
