//! Download an archive from the seeders that hold its BLAKE3 pin.
//!
//! Modn asks for the blob whose hash is the catalog pin, so iroh-blobs checks
//! every chunk against the pin while it streams; a peer never supplies a hash.
//! A peer that fails or sends a bad chunk is dropped and the next one is
//! tried. Downloads use a new endpoint key each time, never the seeding key.

use super::directory::{PinDirectory, Seeder};
use crate::pack::peer::{self, Network};
use anyhow::{anyhow, bail, Result};
use iroh::address_lookup::MemoryLookup;
use iroh::{EndpointAddr, EndpointId, SecretKey};
use iroh_blobs::api::blobs::BlobStatus;
use iroh_blobs::store::fs::FsStore;
use iroh_blobs::Hash;
use modn_core::acquisition::{PeerFetch, SourceAttempt, SourceFailure};
use modn_core::progress::OperationControl;
use modn_core::seeding::unix;
use std::net::SocketAddr;
use std::path::Path;
use std::str::FromStr;
use std::time::{Duration, SystemTime};

/// How long one peer may take to start and finish a download.
const PEER_TIMEOUT: Duration = Duration::from_secs(120);

/// The label of the lookup step in the install plan.
pub(crate) fn lookup_label(pin: &str) -> String {
    format!("peers by BLAKE3 {pin}")
}

/// Download the archive with BLAKE3 `pin` into `staging/archive`.
pub(crate) fn from_peers(pin: &str, staging: &Path, control: &OperationControl) -> PeerFetch {
    let label = lookup_label(pin);
    match peer::runtime().and_then(|runtime| runtime.block_on(fetch(pin, staging, control))) {
        Ok(Some(fetch)) => fetch,
        Ok(None) => refused(label, "no seeder announced this archive".to_owned()),
        Err(error) => refused(label, format!("{error:#}")),
    }
}

/// Look up the seeders of `pin` and try them in turn; `None` when no seeder
/// announced it.
async fn fetch(pin: &str, staging: &Path, control: &OperationControl) -> Result<Option<PeerFetch>> {
    let seeders = PinDirectory::new()
        .await?
        .lookup(pin, unix(SystemTime::now()))
        .await?;
    if seeders.is_empty() {
        return Ok(None);
    }
    download(pin, staging, &seeders, control).await.map(Some)
}

fn refused(label: String, reason: String) -> PeerFetch {
    PeerFetch::new(
        vec![SourceAttempt::failed(
            label,
            1,
            SourceFailure::Refused(reason),
        )],
        None,
    )
}

async fn download(
    pin: &str,
    staging: &Path,
    seeders: &[Seeder],
    control: &OperationControl,
) -> Result<PeerFetch> {
    let hash =
        Hash::from_str(pin).map_err(|error| anyhow!("{pin} is not a BLAKE3 pin: {error}"))?;
    let network = Network::new(&[])?;
    {
        let store = FsStore::load(staging.join("store"))
            .await
            .map_err(|error| anyhow!("cannot open the peer download store: {error}"))?;
        let lookup = MemoryLookup::new();
        let mut peers = Vec::new();
        for seeder in seeders {
            let Ok(id) = EndpointId::from_bytes(&seeder.endpoint) else {
                continue;
            };
            let mut addr = EndpointAddr::new(id);
            if let Some(direct) = seeder.addr {
                addr = addr.with_ip_addr(SocketAddr::V4(direct));
            }
            lookup.add_endpoint_info(addr);
            peers.push(id);
        }
        let endpoint = network.bind(SecretKey::generate(), lookup).await?;
        let mut attempts = Vec::new();
        let archive = staging.join("archive");
        for id in peers {
            control.checkpoint()?;
            let label = format!("peer {id}");
            let fetched = tokio::time::timeout(PEER_TIMEOUT, async {
                peer::fetch(&store, &endpoint, id, hash).await?;
                match store.blobs().status(hash).await {
                    Ok(BlobStatus::Complete { .. }) => {}
                    _ => bail!("the peer did not send the whole archive"),
                }
                peer::export(&store, hash, &archive).await
            })
            .await
            .unwrap_or_else(|_| Err(anyhow!("the peer did not answer in time")));
            match fetched {
                Ok(()) => {
                    attempts.push(SourceAttempt::ok(label, 1));
                    endpoint.close().await;
                    return Ok(PeerFetch::new(attempts, Some(archive)));
                }
                Err(error) => attempts.push(SourceAttempt::failed(
                    label,
                    1,
                    SourceFailure::Network(format!("{error:#}")),
                )),
            }
        }
        endpoint.close().await;
        Ok(PeerFetch::new(attempts, None))
    }
}
