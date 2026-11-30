//! Direct pack transfers between two PCs over iroh.
//!
//! The sharing PC serves the pack assets as one iroh-blobs collection, named
//! as the assets of a GitHub release. iroh-blobs verifies every blob against
//! its BLAKE3 hash while it streams. The BLAKE3 pin of a pack archive is
//! that hash, so the importer compares the collection entry with the pack
//! pin before it downloads the archive; the ticket hash is never a pin.

use super::content::AssetData;
use super::remote::AssetSource;
use anyhow::{anyhow, bail, Context, Result};
use iroh::address_lookup::MemoryLookup;
use iroh::endpoint::presets;
use iroh::protocol::Router;
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey};
use iroh_blobs::api::blobs::{AddPathOptions, BlobStatus, ImportMode};
use iroh_blobs::api::downloader::Shuffled;
use iroh_blobs::api::TempTag;
use iroh_blobs::format::collection::Collection;
use iroh_blobs::store::fs::FsStore;
use iroh_blobs::ticket::BlobTicket;
use iroh_blobs::{BlobFormat, BlobsProtocol, Hash, HashAndFormat};
use modn_core::buckets::pack_peer_local;
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// The file in the Modn profile folder that holds the endpoint secret key.
const SECRET_KEY_FILE: &str = "peer-secret.key";
/// How long a share waits for its home relay before it prints the ticket.
const ONLINE_TIMEOUT: Duration = Duration::from_secs(30);
/// How long an import waits for the publisher to answer.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);

/// How an endpoint reaches other endpoints.
pub(crate) struct Network {
    relays: Vec<RelayUrl>,
    /// A test build without relays or discovery, which dials direct
    /// addresses only.
    local: bool,
}

impl Network {
    /// The n0 relays and discovery, or the given relay list.
    pub(crate) fn new(relays: &[String]) -> Result<Self> {
        let relays = relays
            .iter()
            .map(|relay| {
                relay
                    .parse::<RelayUrl>()
                    .map_err(|error| anyhow!("the relay URL {relay} is invalid: {error}"))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            relays,
            local: pack_peer_local(),
        })
    }

    pub(crate) fn local(&self) -> bool {
        self.local
    }

    pub(crate) async fn bind(&self, secret: SecretKey, lookup: MemoryLookup) -> Result<Endpoint> {
        let builder = if self.local {
            Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled)
        } else if self.relays.is_empty() {
            Endpoint::builder(presets::N0)
        } else {
            Endpoint::builder(presets::N0).relay_mode(RelayMode::custom(self.relays.clone()))
        };
        builder
            .secret_key(secret)
            .address_lookup(lookup)
            .bind()
            .await
            .map_err(|error| anyhow!("cannot open the peer endpoint: {error}"))
    }

    /// The address that a ticket carries: the endpoint ID and its relay
    /// URL. Peers find direct addresses through discovery, so stale ones
    /// never enter a ticket. A local test build keeps the direct addresses.
    fn ticket_addr(&self, addr: EndpointAddr) -> EndpointAddr {
        if self.local {
            return addr;
        }
        addr.relay_urls()
            .cloned()
            .fold(EndpointAddr::new(addr.id), EndpointAddr::with_relay_url)
    }
}

pub(crate) fn runtime() -> Result<Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("cannot start the peer runtime")
}

/// The saved endpoint secret key, so the endpoint ID stays the same after a
/// restart. The first call creates it.
pub(super) fn secret_key(roots: &ManagerRoots) -> Result<SecretKey> {
    key_at(&roots.profile().join(SECRET_KEY_FILE))
}

/// The endpoint secret key saved in `file`. The first call creates it.
pub(crate) fn key_at(file: &Path) -> Result<SecretKey> {
    if file.exists() {
        let text = std::fs::read_to_string(file)
            .with_context(|| format!("read the peer key {}", file.display()))?;
        let bytes: [u8; 32] = decode_hex(text.trim())
            .and_then(|bytes| bytes.try_into().ok())
            .with_context(|| format!("the peer key {} is malformed", file.display()))?;
        return Ok(SecretKey::from_bytes(&bytes));
    }
    let key = SecretKey::generate();
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let text: String = key
        .to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    std::fs::write(file, text).with_context(|| format!("write the peer key {}", file.display()))?;
    Ok(key)
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(text.get(index..index + 2)?, 16).ok())
        .collect()
}

/// A running share. Dropping it stops serving.
pub(super) struct Serving {
    pub(super) router: Router,
    pub(super) ticket: BlobTicket,
    _store: FsStore,
    _tags: Vec<TempTag>,
    _folder: TempDir,
}

/// Serve `assets` as one collection and return its ticket.
pub(super) async fn serve(
    network: &Network,
    secret: SecretKey,
    assets: Vec<(String, AssetData)>,
) -> Result<Serving> {
    let folder = tempfile::tempdir().context("create a folder for the shared pack")?;
    let store = FsStore::load(folder.path().join("store"))
        .await
        .map_err(|error| anyhow!("cannot open the share store: {error}"))?;
    let mut tags = Vec::new();
    let mut collection = Collection::default();
    for (name, data) in assets {
        let tag = match data {
            AssetData::Bytes(bytes) => store.add_bytes(bytes).temp_tag().await,
            AssetData::File(path) => {
                store
                    .add_path_with_opts(AddPathOptions {
                        path,
                        format: BlobFormat::Raw,
                        mode: ImportMode::TryReference,
                    })
                    .temp_tag()
                    .await
            }
        }
        .map_err(|error| anyhow!("cannot add {name} to the share: {error}"))?;
        collection.push(name, tag.hash());
        tags.push(tag);
    }
    let root = collection
        .store(&store)
        .await
        .map_err(|error| anyhow!("cannot store the share collection: {error}"))?;
    let endpoint = network.bind(secret, MemoryLookup::new()).await?;
    if !network.local
        && tokio::time::timeout(ONLINE_TIMEOUT, endpoint.online())
            .await
            .is_err()
    {
        eprintln!("warning: no relay answered; peers behind NAT may not reach this PC");
    }
    let addr = network.ticket_addr(endpoint.addr());
    let ticket = BlobTicket::new(addr, root.hash(), BlobFormat::HashSeq);
    tags.push(root);
    let router = Router::builder(endpoint)
        .accept(iroh_blobs::ALPN, BlobsProtocol::new(&store, None))
        .spawn();
    Ok(Serving {
        router,
        ticket,
        _store: store,
        _tags: tags,
        _folder: folder,
    })
}

/// The assets of a shared pack on another PC.
pub(super) struct PeerAssets {
    runtime: Runtime,
    endpoint: Endpoint,
    store: FsStore,
    provider: EndpointId,
    assets: Vec<(String, Hash)>,
    _folder: TempDir,
}

impl PeerAssets {
    /// Dial the publisher of `ticket` and read the asset names.
    pub(super) fn connect(ticket: &BlobTicket, network: &Network) -> Result<Self> {
        if ticket.format() != BlobFormat::HashSeq {
            bail!("the ticket does not name a shared pack");
        }
        let runtime = runtime()?;
        let folder = tempfile::tempdir().context("create a folder for the pack download")?;
        let (endpoint, store, assets) = runtime.block_on(async {
            let store = FsStore::load(folder.path().join("store"))
                .await
                .map_err(|error| anyhow!("cannot open the download store: {error}"))?;
            let lookup = MemoryLookup::new();
            lookup.add_endpoint_info(ticket.addr().clone());
            let endpoint = network.bind(SecretKey::generate(), lookup).await?;
            let provider = ticket.addr().id;
            let root = ticket.hash();
            tokio::time::timeout(CONNECT_TIMEOUT, async {
                fetch(&store, &endpoint, provider, root).await?;
                let meta = iroh_blobs::hashseq::HashSeq::try_from(
                    store
                        .blobs()
                        .get_bytes(root)
                        .await
                        .map_err(|error| anyhow!("{error}"))?,
                )
                .map_err(|error| anyhow!("the shared pack is malformed: {error}"))?
                .iter()
                .next()
                .context("the shared pack is empty")?;
                fetch(&store, &endpoint, provider, meta).await
            })
            .await
            .map_err(|_| {
                anyhow!("the publisher did not answer; their PC must stay online with `modn pack share`")
            })??;
            let collection = Collection::load(root, &*store)
                .await
                .map_err(|error| anyhow!("the shared pack is malformed: {error}"))?;
            let assets = collection.iter().cloned().collect();
            anyhow::Ok((endpoint, store, assets))
        })?;
        Ok(Self {
            runtime,
            endpoint,
            store,
            provider: ticket.addr().id,
            assets,
            _folder: folder,
        })
    }

    fn hash(&self, name: &str) -> Option<Hash> {
        self.assets
            .iter()
            .find(|(asset, _)| asset == name)
            .map(|(_, hash)| *hash)
    }
}

impl AssetSource for PeerAssets {
    fn download(&mut self, name: &str, file: PathBuf, limit: u64) -> Result<Option<PathBuf>> {
        let Some(hash) = self.hash(name) else {
            return Ok(None);
        };
        self.runtime.block_on(async {
            fetch(&self.store, &self.endpoint, self.provider, hash).await?;
            let size = match self.store.blobs().status(hash).await {
                Ok(BlobStatus::Complete { size }) => size,
                _ => bail!("the download of {name} did not complete"),
            };
            if size > limit {
                bail!("the shared asset {name} is larger than {limit} bytes");
            }
            export(&self.store, hash, &file).await
        })?;
        Ok(Some(file))
    }

    fn check_pin(&self, name: &str, pin: &str) -> Result<()> {
        match self.hash(name) {
            Some(hash) if !hash.to_hex().eq_ignore_ascii_case(pin) => Err(coded(
                ErrorCode::DigestMismatch,
                format!(
                    "the publisher serves {name} with BLAKE3 {}, but the pack pins {pin}",
                    hash.to_hex()
                ),
            )),
            _ => Ok(()),
        }
    }
}

impl Drop for PeerAssets {
    fn drop(&mut self) {
        self.runtime.block_on(self.endpoint.close());
    }
}

pub(crate) async fn fetch(
    store: &FsStore,
    endpoint: &Endpoint,
    provider: EndpointId,
    hash: Hash,
) -> Result<()> {
    store
        .downloader(endpoint)
        .download(HashAndFormat::raw(hash), Shuffled::new(vec![provider]))
        .await
        .map_err(|error| anyhow!("cannot download from the publisher: {error}"))
}

pub(crate) async fn export(store: &FsStore, hash: Hash, file: &Path) -> Result<()> {
    store
        .blobs()
        .export(hash, file)
        .finish()
        .await
        .map(|_| ())
        .map_err(|error| anyhow!("cannot write {}: {error}", file.display()))
}

#[cfg(test)]
#[path = "peer_tests.rs"]
mod tests;
