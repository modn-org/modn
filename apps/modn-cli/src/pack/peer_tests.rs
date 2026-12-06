use super::*;
use crate::pack::remote::fetch_from;
use modn_core::buckets::{Pack, PackFile, PackOrigin, PackPackage};
use modn_core::error::code_of;
use modn_core::progress::{CancellationToken, OperationControl};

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

fn assets(pin: &str) -> Vec<(String, AssetData)> {
    vec![
        ("pack.json".to_owned(), AssetData::Bytes(pack_text(pin))),
        (
            "base-1.0.zip".to_owned(),
            AssetData::Bytes(ARCHIVE.to_vec()),
        ),
    ]
}

/// Serve a pack that pins the archive to `pin` on one node, and dial it
/// from a second node.
fn share_and_connect(runtime: &Runtime, pin: &str) -> (Serving, PeerAssets) {
    let serving = runtime
        .block_on(serve(&local(), SecretKey::generate(), assets(pin)))
        .expect("serve");
    let peer = PeerAssets::connect(
        &serving.ticket,
        &local(),
        &OperationControl::default(),
        &CancellationToken::new(),
    )
    .expect("connect");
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
fn a_pinned_asset_the_publisher_omits_is_refused_before_download() {
    let runtime = runtime().expect("runtime");
    let pin = blake3::hash(ARCHIVE).to_hex().to_string();
    let serving = runtime
        .block_on(serve(
            &local(),
            SecretKey::generate(),
            vec![("pack.json".to_owned(), AssetData::Bytes(pack_text(&pin)))],
        ))
        .expect("serve");
    let mut peer = PeerAssets::connect(
        &serving.ticket,
        &local(),
        &OperationControl::default(),
        &CancellationToken::new(),
    )
    .expect("connect");
    let folder = tempfile::tempdir().expect("folder");

    let error = fetch_from(
        &mut peer,
        "the test share",
        "iroh:test",
        true,
        &roots(&folder),
    )
    .err()
    .expect("a missing pinned asset fails");

    assert_eq!(
        code_of(&error),
        Some(ErrorCode::DigestMismatch),
        "{error:#}"
    );
    assert!(format!("{error:#}").contains("base-1.0.zip"), "{error:#}");
}

#[test]
fn an_oversized_asset_is_refused_before_it_is_written() {
    let runtime = runtime().expect("runtime");
    let pin = blake3::hash(ARCHIVE).to_hex().to_string();
    let (_serving, mut peer) = share_and_connect(&runtime, &pin);
    let folder = tempfile::tempdir().expect("folder");
    let file = folder.path().join("base-1.0.zip");
    let limit = ARCHIVE.len() as u64 - 1;

    let error = peer
        .download("base-1.0.zip", file.clone(), limit)
        .expect_err("an oversized asset fails");

    let message = format!("{error:#}");
    assert!(message.contains("larger than"), "{message}");
    assert!(message.contains(&limit.to_string()), "{message}");
    assert!(!file.exists(), "the oversized asset was written");
    let hash = peer.hash("base-1.0.zip").expect("listed");
    let stored = runtime
        .block_on(peer.store.blobs().has(hash))
        .expect("status");
    assert!(!stored, "the oversized asset was downloaded");
}

#[test]
fn a_cancelled_connect_reports_cancelled() {
    let runtime = runtime().expect("runtime");
    let pin = blake3::hash(ARCHIVE).to_hex().to_string();
    let serving = runtime
        .block_on(serve(&local(), SecretKey::generate(), assets(&pin)))
        .expect("serve");
    let token = CancellationToken::new();
    token.cancel();
    let control = OperationControl::new(token, |_event| {});

    let error = PeerAssets::connect(
        &serving.ticket,
        &local(),
        &control,
        &CancellationToken::new(),
    )
    .err()
    .expect("a cancelled connect fails");

    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled), "{error:#}");
}

#[test]
fn a_cancelled_download_reports_cancelled_without_writing() {
    let runtime = runtime().expect("runtime");
    let pin = blake3::hash(ARCHIVE).to_hex().to_string();
    let (_serving, mut peer) = share_and_connect(&runtime, &pin);
    let folder = tempfile::tempdir().expect("folder");
    let file = folder.path().join("base-1.0.zip");
    peer.control.token().cancel();

    let error = peer
        .download("base-1.0.zip", file.clone(), 1024)
        .expect_err("a cancelled download fails");

    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled), "{error:#}");
    assert!(!file.exists(), "the cancelled asset was written");
}

#[test]
fn an_interrupt_cancels_a_download() {
    let runtime = runtime().expect("runtime");
    let pin = blake3::hash(ARCHIVE).to_hex().to_string();
    let (_serving, mut peer) = share_and_connect(&runtime, &pin);
    let folder = tempfile::tempdir().expect("folder");
    let file = folder.path().join("base-1.0.zip");
    peer.interrupt.cancel();

    let error = peer
        .download("base-1.0.zip", file.clone(), 1024)
        .expect_err("an interrupted download fails");

    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled), "{error:#}");
    assert!(!file.exists(), "the interrupted asset was written");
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
fn an_existing_secret_key_is_not_overwritten() {
    let folder = tempfile::tempdir().expect("folder");
    let roots = roots(&folder);
    let file = roots.profile().join(SECRET_KEY_FILE);
    let first = secret_key(&roots).expect("create");
    let text = std::fs::read_to_string(&file).expect("read key");
    let second = secret_key(&roots).expect("load");
    assert_eq!(first.public(), second.public());
    assert_eq!(std::fs::read_to_string(&file).expect("read key"), text);
}

fn file_names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_new_key_is_persisted_without_replacing_or_leaving_a_temp_file() {
    let folder = tempfile::tempdir().expect("folder");
    let file = folder.path().join(SECRET_KEY_FILE);
    std::fs::write(&file, "existing").expect("existing key");

    let error = create_key_file(&file, "replacement").expect_err("a no-clobber create fails");

    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read_to_string(&file).expect("key"), "existing");
    assert_eq!(file_names(folder.path()), [SECRET_KEY_FILE.to_owned()]);

    std::fs::remove_file(&file).expect("remove key");
    create_key_file(&file, "the new key").expect("create");
    assert_eq!(std::fs::read_to_string(&file).expect("key"), "the new key");
    assert_eq!(file_names(folder.path()), [SECRET_KEY_FILE.to_owned()]);
}

#[cfg(unix)]
#[test]
fn a_new_secret_key_is_private() {
    use std::os::unix::fs::PermissionsExt;

    let folder = tempfile::tempdir().expect("folder");
    let roots = roots(&folder);
    secret_key(&roots).expect("create");
    let mode = std::fs::metadata(roots.profile().join(SECRET_KEY_FILE))
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn concurrent_first_runs_converge_on_one_key() {
    let folder = tempfile::tempdir().expect("folder");
    let roots = roots(&folder);
    let keys = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| secret_key(&roots).expect("key")))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("join").public())
            .collect::<Vec<_>>()
    });
    assert!(keys.windows(2).all(|pair| pair[0] == pair[1]));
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
