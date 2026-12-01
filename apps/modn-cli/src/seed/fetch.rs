//! Download an archive from the seeders that hold its BLAKE3 pin.
//!
//! Modn asks for the blob whose hash is the catalog pin, so iroh-blobs checks
//! every chunk against the pin while it streams; a peer never supplies a hash.
//! A peer that fails or sends a bad chunk is dropped and the next one is
//! tried. Downloads use a new endpoint key each time, never the seeding key.

use super::directory::{PinDirectory, Seeder};
use crate::cancellation::bounded;
use crate::pack::peer::{self, Network};
use anyhow::{anyhow, bail, Result};
use iroh::address_lookup::MemoryLookup;
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use iroh_blobs::api::blobs::BlobStatus;
use iroh_blobs::get::request::get_verified_size;
use iroh_blobs::store::fs::FsStore;
use iroh_blobs::Hash;
use modn_core::acquisition::{PeerFetch, SourceAttempt, SourceFailure, MAX_DOWNLOAD_BYTES};
use modn_core::error::{code_of, ErrorCode};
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
///
/// # Errors
///
/// Returns [`ErrorCode::Cancelled`] when the operation is cancelled; a lookup
/// or peer failure is reported as a refused or failed attempt instead.
pub(crate) fn from_peers(
    pin: &str,
    staging: &Path,
    control: &OperationControl,
) -> Result<PeerFetch> {
    let label = lookup_label(pin);
    match peer::runtime().and_then(|runtime| runtime.block_on(fetch(pin, staging, control))) {
        Ok(Some(fetched)) => Ok(fetched),
        Ok(None) => Ok(refused(
            label,
            "no seeder announced this archive".to_owned(),
        )),
        Err(error) if code_of(&error) == Some(ErrorCode::Cancelled) => Err(error),
        Err(error) => Ok(refused(label, format!("{error:#}"))),
    }
}

/// Look up the seeders of `pin` and try them in turn; `None` when no seeder
/// announced it.
async fn fetch(pin: &str, staging: &Path, control: &OperationControl) -> Result<Option<PeerFetch>> {
    let now = unix(SystemTime::now());
    let lookup = bounded(
        control,
        None,
        PEER_TIMEOUT,
        || anyhow!("the seeder lookup did not answer in time"),
        async { PinDirectory::new().await?.lookup(pin, now).await },
    )
    .await?;
    if lookup.is_empty() {
        return Ok(None);
    }
    let network = Network::new(&[])?;
    download(&network, pin, staging, &lookup, control, MAX_DOWNLOAD_BYTES)
        .await
        .map(Some)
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

/// Ask `addr` for the verified size of `hash` before any transfer.
async fn verified_size(endpoint: &Endpoint, addr: &EndpointAddr, hash: Hash) -> Result<u64> {
    let connection = endpoint
        .connect(addr.clone(), iroh_blobs::ALPN)
        .await
        .map_err(|error| anyhow!("cannot ask the peer for the archive size: {error}"))?;
    let size = get_verified_size(&connection, &hash)
        .await
        .map(|(size, _)| size)
        .map_err(|error| anyhow!("cannot ask the peer for the archive size: {error}"));
    connection.close(0u32.into(), b"done");
    size
}

fn check_archive_size(size: u64, limit: u64) -> Result<()> {
    if size > limit {
        bail!("the peer archive is {size} bytes, larger than the {limit} byte limit");
    }
    Ok(())
}

async fn download(
    network: &Network,
    pin: &str,
    staging: &Path,
    seeders: &[Seeder],
    control: &OperationControl,
    limit: u64,
) -> Result<PeerFetch> {
    let hash =
        Hash::from_str(pin).map_err(|error| anyhow!("{pin} is not a BLAKE3 pin: {error}"))?;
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
        lookup.add_endpoint_info(addr.clone());
        peers.push(addr);
    }
    let endpoint = network.bind(SecretKey::generate(), lookup).await?;
    let mut attempts = Vec::new();
    let archive = staging.join("archive");
    for addr in peers {
        if let Err(error) = control.checkpoint() {
            endpoint.close().await;
            let _ = store.shutdown().await;
            return Err(error.into());
        }
        let label = format!("peer {}", addr.id);
        let fetched = bounded(
            control,
            None,
            PEER_TIMEOUT,
            || anyhow!("the peer did not answer in time"),
            async {
                let size = verified_size(&endpoint, &addr, hash).await?;
                check_archive_size(size, limit)?;
                peer::fetch(&store, &endpoint, addr.id, hash).await?;
                match store.blobs().status(hash).await {
                    Ok(BlobStatus::Complete { size }) => check_archive_size(size, limit)?,
                    _ => bail!("the peer did not send the whole archive"),
                }
                peer::export(&store, hash, &archive).await
            },
        )
        .await;
        match fetched {
            Ok(()) => {
                attempts.push(SourceAttempt::ok(label, 1));
                endpoint.close().await;
                let _ = store.shutdown().await;
                return Ok(PeerFetch::new(attempts, Some(archive)));
            }
            Err(error) if code_of(&error) == Some(ErrorCode::Cancelled) => {
                endpoint.close().await;
                let _ = store.shutdown().await;
                return Err(error);
            }
            Err(error) => attempts.push(SourceAttempt::failed(
                label,
                1,
                SourceFailure::Network(format!("{error:#}")),
            )),
        }
    }
    endpoint.close().await;
    let _ = store.shutdown().await;
    Ok(PeerFetch::new(attempts, None))
}

#[cfg(test)]
#[path = "fetch_tests.rs"]
mod tests;
