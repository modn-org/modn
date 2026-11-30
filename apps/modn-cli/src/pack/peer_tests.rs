use super::*;
use crate::pack::remote::fetch_from;
use modn_core::buckets::{Pack, PackFile, PackOrigin, PackPackage};
use modn_core::error::code_of;

const ARCHIVE: &[u8] = b"the archive bytes";

fn local() -> Network {
    Network {
        relays: Vec::new(),
        local: true,
    }
}

fn pack_text(pin: &str) -> Vec<u8> {
    Pack::new(
        "test-game".to_owned(),
        vec![PackPackage::new(
            "kit".to_owned(),
            "base".to_owned(),
            "1.0".to_owned(),
            pin.to_owned(),
        )],
    )
    .and_then(|pack| {
        pack.with_files(vec![PackFile::new(
            "base".to_owned(),
            "base-1.0.zip".to_owned(),
            PackOrigin::new("kit/test-game/base".to_owned(), None, Vec::new()),
        )])
    })
    .and_then(|pack| pack.to_json())
    .expect("pack")
    .into_bytes()
}

/// Serve a pack that pins the archive to `pin` on one node, and dial it
/// from a second node.
fn share_and_connect(runtime: &Runtime, pin: &str) -> (Serving, PeerAssets) {
    let assets = vec![
        ("pack.json".to_owned(), AssetData::Bytes(pack_text(pin))),
        (
            "base-1.0.zip".to_owned(),
            AssetData::Bytes(ARCHIVE.to_vec()),
        ),
    ];
    let serving = runtime
        .block_on(serve(&local(), SecretKey::generate(), assets))
        .expect("serve");
    let peer = PeerAssets::connect(&serving.ticket, &local()).expect("connect");
    (serving, peer)
}

fn roots(folder: &TempDir) -> ManagerRoots {
    ManagerRoots::new(
        &folder.path().join("data"),
        Some(&folder.path().join("state")),
    )
}

#[test]
fn a_pack_transfers_between_two_local_nodes_and_matches_its_pin() {
    let runtime = runtime().expect("runtime");
    let pin = blake3::hash(ARCHIVE).to_hex().to_string();
    let (_serving, mut peer) = share_and_connect(&runtime, &pin);
    let folder = tempfile::tempdir().expect("folder");

    let fetched = fetch_from(
        &mut peer,
        "the test share",
        "iroh:test",
        true,
        &roots(&folder),
    )
    .expect("fetch");

    assert_eq!(fetched.archives.len(), 1);
    assert_eq!(
        std::fs::read(&fetched.archives[0]).expect("archive"),
        ARCHIVE
    );
    assert_eq!(fetched.bytes, pack_text(&pin));
    let missing = peer
        .download("absent.zip", folder.path().join("absent.zip"), 1024)
        .expect("lookup");
    assert!(missing.is_none());
}

#[test]
fn an_archive_whose_hash_differs_from_the_pack_pin_is_refused_before_download() {
    let runtime = runtime().expect("runtime");
    let wrong = blake3::hash(b"other bytes").to_hex().to_string();
    let (_serving, mut peer) = share_and_connect(&runtime, &wrong);
    let folder = tempfile::tempdir().expect("folder");

    let error = fetch_from(
        &mut peer,
        "the test share",
        "iroh:test",
        true,
        &roots(&folder),
    )
    .err()
    .expect("a pin mismatch fails");

    assert_eq!(
        code_of(&error),
        Some(ErrorCode::DigestMismatch),
        "{error:#}"
    );
    assert!(format!("{error:#}").contains(&wrong), "{error:#}");
    let archive = peer.hash("base-1.0.zip").expect("listed");
    let stored = runtime
        .block_on(peer.store.blobs().has(archive))
        .expect("status");
    assert!(!stored, "the mismatched archive was downloaded");
}

#[test]
fn the_endpoint_secret_key_survives_a_restart() {
    let folder = tempfile::tempdir().expect("folder");
    let roots = roots(&folder);
    let first = secret_key(&roots).expect("create");
    let second = secret_key(&roots).expect("load");
    assert_eq!(first.public(), second.public());
}

#[test]
fn a_ticket_carries_the_relay_url_but_no_direct_address() {
    let network = Network::new(&["https://relay.example.test./".to_owned()]).expect("network");
    let relay: RelayUrl = "https://relay.example.test./".parse().expect("relay");
    let id = SecretKey::generate().public();
    let addr = EndpointAddr::new(id)
        .with_relay_url(relay.clone())
        .with_ip_addr("192.0.2.1:4433".parse().expect("ip"));

    let ticket = Network {
        local: false,
        ..network
    }
    .ticket_addr(addr);

    assert_eq!(ticket.id, id);
    assert_eq!(ticket.relay_urls().collect::<Vec<_>>(), [&relay]);
    assert_eq!(ticket.ip_addrs().count(), 0);
    assert!(Network::new(&["not a url".to_owned()]).is_err());
}
