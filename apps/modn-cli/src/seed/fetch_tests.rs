use super::*;
use crate::pack::peer::{self, Network};
use iroh::protocol::Router;
use iroh_blobs::BlobsProtocol;
use modn_core::progress::{CancellationToken, OperationControl};
use std::net::{Ipv4Addr, SocketAddrV4};

const PIN: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn local_addr(endpoint: &Endpoint) -> SocketAddrV4 {
    endpoint
        .addr()
        .ip_addrs()
        .find_map(|addr| match addr {
            SocketAddr::V4(v4) => Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, v4.port())),
            SocketAddr::V6(_) => None,
        })
        .expect("a direct local address")
}

#[test]
fn an_oversized_peer_blob_is_refused_before_download() {
    let runtime = peer::runtime().expect("runtime");
    runtime.block_on(async {
        let network = Network::local_only();
        let folder = tempfile::tempdir().expect("folder");
        let provider = FsStore::load(folder.path().join("provider"))
            .await
            .expect("provider store");
        let tag = provider
            .add_bytes(vec![7u8; 4096])
            .temp_tag()
            .await
            .expect("add");
        let endpoint = network
            .bind(SecretKey::generate(), MemoryLookup::new())
            .await
            .expect("bind");
        let addr = local_addr(&endpoint);
        let router = Router::builder(endpoint)
            .accept(iroh_blobs::ALPN, BlobsProtocol::new(&provider, None))
            .spawn();
        let seeder = Seeder {
            endpoint: *router.endpoint().id().as_bytes(),
            announced: unix(SystemTime::now()),
            addr: Some(addr),
        };
        let staging = tempfile::tempdir().expect("staging");
        let pin = tag.hash().to_hex().to_string();

        let fetched = download(
            &network,
            &pin,
            staging.path(),
            &[seeder],
            &OperationControl::default(),
            1024,
        )
        .await
        .expect("a refused attempt");

        assert!(fetched.archive.is_none(), "{fetched:?}");
        let failure = fetched.attempts[0].failure.as_ref().expect("failure");
        assert!(failure.to_string().contains("larger than"), "{failure}");
        assert!(!staging.path().join("archive").exists());
        let downloader = FsStore::load(staging.path().join("store"))
            .await
            .expect("download store");
        assert!(
            !downloader.blobs().has(tag.hash()).await.expect("status"),
            "the oversized blob was downloaded"
        );
        drop(tag);
        router.shutdown().await.expect("shutdown");
    });
}

#[test]
fn a_cancelled_lookup_reports_cancelled() {
    let token = CancellationToken::new();
    token.cancel();
    let control = OperationControl::new(token, |_event| {});
    let staging = tempfile::tempdir().expect("staging");

    let error = from_peers(PIN, staging.path(), &control).expect_err("a cancelled lookup fails");

    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled), "{error:#}");
}
