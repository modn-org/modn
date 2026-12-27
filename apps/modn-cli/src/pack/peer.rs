use super::content::AssetData;
use super::remote::AssetSource;
use crate::cancellation::bounded;
use anyhow::{anyhow, bail, Context, Result};
use iroh::address_lookup::MemoryLookup;
use iroh::endpoint::presets;
use iroh::protocol::Router;
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey};
use iroh_blobs::api::blobs::{AddPathOptions, BlobStatus, ImportMode};
use iroh_blobs::api::downloader::Shuffled;
use iroh_blobs::api::TempTag;
use iroh_blobs::format::collection::Collection;
use iroh_blobs::get::request::get_verified_size;
use iroh_blobs::store::fs::FsStore;
use iroh_blobs::ticket::BlobTicket;
use iroh_blobs::{BlobFormat, BlobsProtocol, Hash, HashAndFormat};
use modn_core::buckets::pack_peer_local;
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::progress::{CancellationToken, OperationControl};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::TempDir;
use tokio::runtime::Runtime;

const SECRET_KEY_FILE: &str = "peer-secret.key";
const ONLINE_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const MAX_METADATA_BYTES: u64 = 1024 * 1024;

pub(crate) struct Network {
    relays: Vec<RelayUrl>,
    local: bool,
}

impl Network {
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

    #[cfg(test)]
    pub(crate) fn local_only() -> Self {
        Self {
            relays: Vec::new(),
            local: true,
        }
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

pub(super) fn secret_key(roots: &ManagerRoots) -> Result<SecretKey> {
    key_at(&roots.profile().join(SECRET_KEY_FILE))
}

pub(crate) fn key_at(file: &Path) -> Result<SecretKey> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let key = SecretKey::generate();
    let text: String = key
        .to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    match create_key_file(file, &text) {
        Ok(()) => Ok(key),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => read_key_file(file),
        Err(error) => Err(error).with_context(|| format!("create the peer key {}", file.display())),
    }
}

fn create_key_file(file: &Path, text: &str) -> std::io::Result<()> {
    let folder = file
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(file)
        .map(|_| ())
        .map_err(|error| error.error)
}

fn read_key_file(file: &Path) -> Result<SecretKey> {
    let text = std::fs::read_to_string(file)
        .with_context(|| format!("read the peer key {}", file.display()))?;
    let bytes = parse_secret_key(&text)
        .with_context(|| format!("the peer key {} is malformed", file.display()))?;
    Ok(SecretKey::from_bytes(&bytes))
}

fn parse_secret_key(text: &str) -> Option<[u8; 32]> {
    decode_hex(text.trim())?.try_into().ok()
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

pub(super) struct Serving {
    pub(super) router: Router,
    pub(super) ticket: BlobTicket,
    _store: FsStore,
    _tags: Vec<TempTag>,
    _folder: TempDir,
}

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

pub(super) struct PeerAssets {
    runtime: Runtime,
    endpoint: Endpoint,
    store: FsStore,
    addr: EndpointAddr,
    assets: Vec<(String, Hash)>,
    control: OperationControl,
    interrupt: CancellationToken,
    _folder: TempDir,
}

impl PeerAssets {
    pub(super) fn connect(
        ticket: &BlobTicket,
        network: &Network,
        control: &OperationControl,
        interrupt: &CancellationToken,
    ) -> Result<Self> {
        if ticket.format() != BlobFormat::HashSeq {
            bail!("the ticket does not name a shared pack");
        }
        let runtime = runtime()?;
        let folder = tempfile::tempdir().context("create a folder for the pack download")?;
        let addr = ticket.addr().clone();
        let (endpoint, store, assets) = runtime.block_on(async {
            let store = FsStore::load(folder.path().join("store"))
                .await
                .map_err(|error| anyhow!("cannot open the download store: {error}"))?;
            let lookup = MemoryLookup::new();
            lookup.add_endpoint_info(addr.clone());
            let endpoint = network.bind(SecretKey::generate(), lookup).await?;
            let assets = bounded(
                control,
                Some(interrupt),
                CONNECT_TIMEOUT,
                || anyhow!("the publisher did not answer; their PC must stay online with `modn pack share`"),
                connect_assets(&endpoint, &store, &addr, ticket.hash(), control, interrupt),
            )
            .await;
            match assets {
                Ok(assets) => Ok((endpoint, store, assets)),
                Err(error) => {
                    endpoint.close().await;
                    Err(error)
                }
            }
        })?;
        Ok(Self {
            runtime,
            endpoint,
            store,
            addr,
            assets,
            control: control.clone(),
            interrupt: interrupt.clone(),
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

async fn connect_assets(
    endpoint: &Endpoint,
    store: &FsStore,
    addr: &EndpointAddr,
    root: Hash,
    control: &OperationControl,
    interrupt: &CancellationToken,
) -> Result<Vec<(String, Hash)>> {
    let root_size = probe_size(endpoint, addr, root, control, interrupt).await?;
    check_metadata_size("the shared pack index", root_size)?;
    fetch(store, endpoint, addr.id, root).await?;
    let links = iroh_blobs::hashseq::HashSeq::try_from(
        store
            .blobs()
            .get_bytes(root)
            .await
            .map_err(|error| anyhow!("{error}"))?,
    )
    .map_err(|error| anyhow!("the shared pack is malformed: {error}"))?;
    let meta = links.iter().next().context("the shared pack is empty")?;
    let meta_size = probe_size(endpoint, addr, meta, control, interrupt).await?;
    check_metadata_size("the shared pack collection", meta_size)?;
    fetch(store, endpoint, addr.id, meta).await?;
    let collection = Collection::load(root, &**store)
        .await
        .map_err(|error| anyhow!("the shared pack is malformed: {error}"))?;
    Ok(collection.iter().cloned().collect())
}

async fn probe_size(
    endpoint: &Endpoint,
    addr: &EndpointAddr,
    hash: Hash,
    control: &OperationControl,
    interrupt: &CancellationToken,
) -> Result<u64> {
    let connection = endpoint
        .connect(addr.clone(), iroh_blobs::ALPN)
        .await
        .map_err(|error| anyhow!("cannot ask the publisher for a shared file size: {error}"))?;
    let size = bounded(
        control,
        Some(interrupt),
        CONNECT_TIMEOUT,
        || {
            anyhow!(
                "the publisher did not answer; their PC must stay online with `modn pack share`"
            )
        },
        async {
            get_verified_size(&connection, &hash)
                .await
                .map(|(size, _)| size)
                .map_err(|error| {
                    anyhow!("cannot ask the publisher for a shared file size: {error}")
                })
        },
    )
    .await;
    connection.close(0u32.into(), b"done");
    size
}

fn check_metadata_size(what: &str, size: u64) -> Result<()> {
    if size > MAX_METADATA_BYTES {
        bail!("{what} is {size} bytes, larger than the {MAX_METADATA_BYTES} byte limit");
    }
    Ok(())
}

fn check_asset_size(name: &str, size: u64, limit: u64) -> Result<()> {
    if size > limit {
        bail!("the shared asset {name} is {size} bytes, larger than the {limit} byte limit");
    }
    Ok(())
}

impl AssetSource for PeerAssets {
    fn download(&mut self, name: &str, file: PathBuf, limit: u64) -> Result<Option<PathBuf>> {
        let Some(hash) = self.hash(name) else {
            return Ok(None);
        };
        let control = self.control.clone();
        let interrupt = self.interrupt.clone();
        let endpoint = &self.endpoint;
        let addr = &self.addr;
        let store = &self.store;
        self.runtime.block_on(async {
            bounded(
                &control,
                Some(&interrupt),
                DOWNLOAD_TIMEOUT,
                || anyhow!("the download of {name} timed out"),
                async {
                    let size = probe_size(endpoint, addr, hash, &control, &interrupt).await?;
                    check_asset_size(name, size, limit)?;
                    fetch(store, endpoint, addr.id, hash).await?;
                    match store.blobs().status(hash).await {
                        Ok(BlobStatus::Complete { size }) => check_asset_size(name, size, limit)?,
                        _ => bail!("the download of {name} did not complete"),
                    }
                    export(store, hash, &file).await
                },
            )
            .await
        })?;
        Ok(Some(file))
    }

    fn check_pin(&self, name: &str, pin: &str) -> Result<()> {
        let Some(hash) = self.hash(name) else {
            return Err(coded(
                ErrorCode::DigestMismatch,
                format!("the publisher does not serve {name}, but the pack pins it as {pin}"),
            ));
        };
        if !hash.to_hex().eq_ignore_ascii_case(pin) {
            return Err(coded(
                ErrorCode::DigestMismatch,
                format!(
                    "the publisher serves {name} with BLAKE3 {}, but the pack pins {pin}",
                    hash.to_hex()
                ),
            ));
        }
        Ok(())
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
