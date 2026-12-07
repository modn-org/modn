//! `modn serve`: the headless seeder.
//!
//! It serves the seeded archives over iroh with the saved seeding key, so its
//! endpoint ID stays the same after a restart. It answers only single-blob
//! requests for seeded pins, limits its upload rate, announces each pin on the
//! DHT and refreshes the announcements while it runs. On a signal it withdraws
//! the announcements and stops.

use super::directory::{PinDirectory, Seeder};
use crate::pack::peer::{self, Network};
use anyhow::{anyhow, Result};
use iroh::address_lookup::MemoryLookup;
use iroh::protocol::Router;
use iroh::Endpoint;
use iroh_blobs::api::blobs::{AddPathOptions, ImportMode};
use iroh_blobs::api::TempTag;
use iroh_blobs::provider::events::{
    AbortReason, EventMask, EventSender, ProviderMessage, RequestMode, ThrottleMode,
};
use iroh_blobs::store::fs::FsStore;
use iroh_blobs::{BlobFormat, BlobsProtocol, Hash};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::progress::interrupt_token;
use modn_core::seeding::{
    seed_refresh_interval, seed_stop_requested, unix, SeedConfig, SeedStore, SeededArchive,
};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const POLL: Duration = Duration::from_millis(200);

/// The seeded pins that the provider may serve, by iroh hash.
type Allowed = Arc<Mutex<HashMap<Hash, String>>>;

/// The archives this seeder serves now: each entry with the tag that keeps
/// its blob in the store.
type Serving = BTreeMap<String, (SeededArchive, TempTag)>;

pub(crate) fn run(roots: &ManagerRoots, json: bool) -> Result<()> {
    let seeds = SeedStore::new(roots);
    let config = seeds.config()?;
    if !config.enabled {
        return Err(coded(
            ErrorCode::SeedingDisabled,
            "seeding is off; run `modn seed <mod>` and accept what peers can see first",
        ));
    }
    let secret = peer::key_at(&seeds.secret_key_path())?;
    let network = Network::new(&[])?;
    let runtime = peer::runtime()?;
    let allowed: Allowed = Arc::default();
    runtime.block_on(async {
        let directory = PinDirectory::new().await?;
        let store = FsStore::load(roots.profile().join("seed").join("store"))
            .await
            .map_err(|error| anyhow!("cannot open the seed store: {error}"))?;
        seeds.prune(SystemTime::now())?;
        let mut serving = Serving::new();
        let opening = plan(serving.keys().map(String::as_str), &seeds.list()?);
        load(&store, &seeds, &mut serving, &allowed, &opening.added).await?;
        let events = events(&config, allowed.clone(), seeds.clone());
        let endpoint = network.bind(secret, MemoryLookup::new()).await?;
        if !network.local()
            && tokio::time::timeout(Duration::from_secs(30), endpoint.online())
                .await
                .is_err()
        {
            eprintln!("warning: no relay answered; peers behind NAT may not reach this PC");
        }
        let router = Router::builder(endpoint)
            .accept(iroh_blobs::ALPN, BlobsProtocol::new(&store, Some(events)))
            .spawn();
        let endpoint = router.endpoint().clone();
        let id = *endpoint.id().as_bytes();
        let addr = direct_addr(&endpoint, network.local());
        announce(&directory, opening.added.iter(), id, addr).await;
        ready(&endpoint, &serving, json)?;
        let mut refreshed = Instant::now();
        while !interrupt_token().is_cancelled() && !seed_stop_requested() {
            tokio::time::sleep(POLL).await;
            if refreshed.elapsed() >= seed_refresh_interval() {
                seeds.prune(SystemTime::now())?;
                let change = plan(serving.keys().map(String::as_str), &seeds.list()?);
                for pin in &change.removed {
                    withdraw(&directory, pin, &id).await;
                    serving.remove(pin);
                }
                load(&store, &seeds, &mut serving, &allowed, &change.added).await?;
                announce(
                    &directory,
                    serving.values().map(|(archive, _)| archive),
                    id,
                    addr,
                )
                .await;
                refreshed = Instant::now();
            }
        }
        for pin in serving.keys() {
            withdraw(&directory, pin, &id).await;
        }
        router
            .shutdown()
            .await
            .map_err(|error| anyhow!("the seeder did not stop cleanly: {error}"))?;
        drop(serving);
        if !json {
            eprintln!("Stopped seeding.");
        }
        anyhow::Ok(())
    })
}

/// The archives to add and the pins to withdraw when `archives` becomes the
/// seeded list.
#[derive(Debug, Default, PartialEq, Eq)]
struct Refresh {
    added: Vec<SeededArchive>,
    removed: Vec<String>,
}

fn plan<'a>(serving: impl Iterator<Item = &'a str>, archives: &[SeededArchive]) -> Refresh {
    let serving: HashSet<&str> = serving.collect();
    let current: HashSet<&str> = archives
        .iter()
        .map(|archive| archive.blake3.as_str())
        .collect();
    Refresh {
        added: archives
            .iter()
            .filter(|archive| !serving.contains(archive.blake3.as_str()))
            .cloned()
            .collect(),
        removed: serving
            .difference(&current)
            .map(|pin| (*pin).to_owned())
            .collect(),
    }
}

/// Add `archives` to the iroh store and to `serving`.
async fn load(
    store: &FsStore,
    seeds: &SeedStore,
    serving: &mut Serving,
    allowed: &Allowed,
    archives: &[SeededArchive],
) -> Result<()> {
    for archive in archives {
        let tag = store
            .add_path_with_opts(AddPathOptions {
                path: seeds.archive_path(&archive.blake3),
                format: BlobFormat::Raw,
                mode: ImportMode::TryReference,
            })
            .temp_tag()
            .await
            .map_err(|error| anyhow!("cannot serve {}: {error}", archive.reference))?;
        if tag.hash().to_hex() != archive.blake3 {
            return Err(coded(
                ErrorCode::DigestMismatch,
                format!(
                    "the seeded copy of {} no longer matches BLAKE3 {}; stop and seed it again",
                    archive.reference, archive.blake3
                ),
            ));
        }
        serving.insert(archive.blake3.clone(), (archive.clone(), tag));
    }
    allow(serving, allowed);
    Ok(())
}

fn allow(serving: &Serving, allowed: &Allowed) {
    let mut pins = allowed.lock().expect("the allowed pins lock");
    pins.clear();
    for (archive, (_, tag)) in serving {
        pins.insert(tag.hash(), archive.clone());
    }
}

fn direct_addr(endpoint: &Endpoint, local: bool) -> Option<SocketAddrV4> {
    endpoint.addr().ip_addrs().find_map(|addr| match addr {
        SocketAddr::V4(v4) if local => Some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, v4.port())),
        SocketAddr::V4(v4) if !v4.ip().is_unspecified() => Some(*v4),
        _ => None,
    })
}

async fn announce<'a>(
    directory: &PinDirectory,
    archives: impl Iterator<Item = &'a SeededArchive>,
    endpoint: [u8; 32],
    addr: Option<SocketAddrV4>,
) {
    let seeder = Seeder {
        endpoint,
        announced: unix(SystemTime::now()),
        addr,
    };
    for archive in archives {
        if let Err(error) = directory.announce(&archive.blake3, &seeder).await {
            eprintln!(
                "warning: could not announce {} on the DHT: {error:#}",
                archive.reference
            );
        }
    }
}

async fn withdraw(directory: &PinDirectory, pin: &str, endpoint: &[u8; 32]) {
    if let Err(error) = directory.withdraw(pin, endpoint).await {
        eprintln!("warning: could not withdraw BLAKE3 {pin} from the DHT: {error:#}");
    }
}

fn ready(endpoint: &Endpoint, serving: &Serving, json: bool) -> Result<()> {
    if json {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "endpoint": endpoint.id().to_string(),
                "archives": serving.keys().collect::<Vec<_>>(),
            }))?
        );
    } else {
        println!(
            "Seeding {} archives as endpoint {}.",
            serving.len(),
            endpoint.id()
        );
    }
    std::io::stdout().flush()?;
    eprintln!("Press Ctrl-C, or send SIGTERM, to stop.");
    Ok(())
}

/// The provider events: serve only whole seeded blobs, record each upload and
/// keep the upload rate under the limit.
fn events(config: &SeedConfig, allowed: Allowed, seeds: SeedStore) -> EventSender {
    let mask = EventMask {
        get: RequestMode::Intercept,
        get_many: RequestMode::Disabled,
        throttle: if config.max_upload_rate.is_some() {
            ThrottleMode::Intercept
        } else {
            ThrottleMode::None
        },
        ..EventMask::DEFAULT
    };
    let rate = config.max_upload_rate;
    let (sender, mut receiver) = EventSender::channel(64, mask);
    let budget = Arc::new(Mutex::new(Instant::now()));
    tokio::spawn(async move {
        while let Some(message) = receiver.recv().await {
            match message {
                ProviderMessage::GetRequestReceived(message) => {
                    let request = &message.request;
                    let pin = allowed
                        .lock()
                        .expect("the allowed pins lock")
                        .get(&request.hash)
                        .cloned();
                    let answer = match pin {
                        Some(pin) if request.ranges.is_blob() => {
                            let seeds = seeds.clone();
                            tokio::task::spawn_blocking(move || {
                                seeds.record_upload(&pin, SystemTime::now())
                            });
                            Ok(())
                        }
                        _ => Err(AbortReason::Permission),
                    };
                    message.tx.send(answer).await.ok();
                }
                ProviderMessage::Throttle(message) => {
                    let wait =
                        rate.map_or(Duration::ZERO, |rate| reserve(&budget, message.size, rate));
                    tokio::spawn(async move {
                        tokio::time::sleep(wait).await;
                        message.tx.send(Ok(())).await.ok();
                    });
                }
                _ => {}
            }
        }
    });
    sender
}

/// Reserve `size` bytes of the upload budget and return how long to wait
/// before sending them.
fn reserve(budget: &Mutex<Instant>, size: u64, rate: u64) -> Duration {
    let cost = Duration::from_secs_f64(size as f64 / rate.max(1) as f64);
    let mut next = budget.lock().expect("the upload budget lock");
    let now = Instant::now();
    let start = (*next).max(now);
    *next = start + cost;
    start - now
}

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
