// The seeders of an archive, found on the Mainline DHT by its BLAKE3 pin.
//
// iroh finds endpoints, not content, and a DHT peer announcement carries only
// an IP address and port. Each pin therefore has one BEP 44 mutable item
// whose key Modn derives from the pin, so anyone who knows the pin can read
// and write it. The item lists the endpoint ID, the time of the last
// announcement and one direct address of each seeder. A list entry is only a
// hint: Modn verifies every downloaded chunk against the pin, so a forged
// entry costs one failed dial. A seeder refreshes its entry while it runs and
// withdraws it when it stops; an entry older than [`ANNOUNCE_TTL`] is ignored.

use anyhow::{anyhow, bail, Result};
use futures_util::StreamExt;
use mainline::async_dht::AsyncDht;
use mainline::errors::{PutMutableError, PutQueryError};
use mainline::{Dht, MutableItem, SigningKey};
use modn_core::buckets::catalog_dht_bootstrap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

pub(crate) const ANNOUNCE_TTL: Duration = Duration::from_secs(60 * 60);
const DERIVE_CONTEXT: &str = "modn 2026-11 seeders of a BLAKE3 archive pin v1";
const ENTRY_LEN: usize = 32 + 8 + 6;
// A mutable DHT item holds at most 1000 bytes.
const MAX_ENTRIES: usize = 20;
const CLOCK_SKEW_SECONDS: u64 = 60;
const PUT_ATTEMPTS: usize = 3;
// Mainline sends each UDP request once. A read that most nodes left
// unanswered can miss the newest list, so it is repeated.
const READ_ATTEMPTS: usize = 3;
// Mainline stores an item on about 20 nodes closest to its key. A write that
// reached half of them or fewer can be missed by a read, so it is repeated.
const STORE_NODES: u32 = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seeder {
    pub(crate) endpoint: [u8; 32],
    pub(crate) announced: u64,
    pub(crate) addr: Option<SocketAddrV4>,
}

impl Seeder {
    fn live(&self, now: u64) -> bool {
        self.announced <= now + CLOCK_SKEW_SECONDS
            && now.saturating_sub(self.announced) <= ANNOUNCE_TTL.as_secs()
    }
}

struct ListRead {
    newest: Option<MutableItem>,
    answered: bool,
    nodes: u32,
}

pub(crate) struct PinDirectory {
    dht: AsyncDht,
}

impl PinDirectory {
    pub(crate) async fn new() -> Result<Self> {
        Self::with_bootstrap(catalog_dht_bootstrap()).await
    }

    pub(crate) async fn with_bootstrap(bootstrap: Option<Vec<String>>) -> Result<Self> {
        let mut builder = Dht::builder();
        builder.port(0);
        if let Some(nodes) = bootstrap {
            builder.bootstrap(&nodes);
        }
        let dht = builder
            .build()
            .map_err(|error| anyhow!("cannot start the DHT client: {error}"))?
            .as_async();
        dht.bootstrapped().await;
        Ok(Self { dht })
    }

    pub(crate) async fn lookup(&self, pin: &str, now: u64) -> Result<Vec<Seeder>> {
        let key = signing_key(pin)?;
        Ok(self
            .read(key.verifying_key().as_bytes())
            .await
            .newest
            .map(|item| decode(item.value()))
            .unwrap_or_default()
            .into_iter()
            .filter(|seeder| seeder.live(now))
            .collect())
    }

    async fn read(&self, public: &[u8; 32]) -> ListRead {
        let mut newest: Option<MutableItem> = None;
        let mut answered = false;
        let mut nodes = 0;
        for _ in 0..READ_ATTEMPTS {
            let lookup = self.dht.get_mutable_detailed(public, None, None);
            newest = lookup
                .items
                .fold(newest, async |newest, item| match newest {
                    Some(newest)
                        if (newest.seq(), newest.value()) >= (item.seq(), item.value()) =>
                    {
                        Some(newest)
                    }
                    _ => Some(item),
                })
                .await;
            let outcome = lookup.outcome.recv().await;
            answered |= outcome.responded() > 0;
            nodes = nodes.max(outcome.queried);
            if outcome.responded() * 2 > outcome.queried {
                break;
            }
        }
        ListRead {
            newest,
            answered,
            nodes,
        }
    }

    pub(crate) async fn announce(&self, pin: &str, seeder: &Seeder) -> Result<()> {
        self.update(pin, |list| {
            list.retain(|entry| entry.endpoint != seeder.endpoint && entry.live(seeder.announced));
            list.insert(0, seeder.clone());
            list.truncate(MAX_ENTRIES);
        })
        .await
    }

    pub(crate) async fn withdraw(&self, pin: &str, endpoint: &[u8; 32]) -> Result<()> {
        self.update(pin, |list| list.retain(|entry| entry.endpoint != *endpoint))
            .await
    }

    async fn update(&self, pin: &str, change: impl Fn(&mut Vec<Seeder>)) -> Result<()> {
        let key = signing_key(pin)?;
        let public = *key.verifying_key().as_bytes();
        let mut unanswered = None;
        let mut stored = false;
        let mut last_write: Option<(Option<MutableItem>, MutableItem)> = None;
        for _ in 0..PUT_ATTEMPTS {
            let ListRead {
                newest: current,
                answered,
                nodes,
            } = self.read(&public).await;
            if !answered {
                unanswered = Some(PutQueryError::Timeout);
                break;
            }
            // Nodes that missed an earlier write refuse the next one too. When
            // the new read shows no newer list, only a write without the
            // condition on the previous version repairs them.
            let stale_nodes = last_write.as_ref().is_some_and(|(before, written)| {
                current == *before || current.as_ref() == Some(written)
            });
            let (mut list, seq, cas) = match &current {
                Some(item) => (decode(item.value()), item.seq() + 1, Some(item.seq())),
                None => (Vec::new(), 1, None),
            };
            change(&mut list);
            let item = MutableItem::new(key.clone(), &encode(&list), seq, None);
            let cas = cas.filter(|_| !stale_nodes);
            match self.dht.put_mutable(item.clone(), cas).await {
                Ok(outcome) if outcome.stored_at * 2 > nodes.min(STORE_NODES) => return Ok(()),
                Ok(_) => {
                    stored = true;
                    last_write = Some((current, item));
                }
                Err(PutMutableError::Concurrency(_)) => {
                    unanswered = None;
                    stored = false;
                    last_write = Some((current, item));
                }
                Err(PutMutableError::Query(
                    error @ (PutQueryError::Timeout | PutQueryError::NoClosestNodes),
                )) => unanswered = Some(error),
                Err(error) => bail!("the DHT did not store the seeder list: {error}"),
            }
        }
        if stored {
            return Ok(());
        }
        if let Some(error) = unanswered {
            bail!("the DHT did not store the seeder list: {error}");
        }
        bail!("other seeders kept changing the seeder list; try again")
    }
}

fn signing_key(pin: &str) -> Result<SigningKey> {
    if pin.len() != 64 || !pin.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("{pin} is not a BLAKE3 pin");
    }
    let seed = blake3::derive_key(DERIVE_CONTEXT, pin.to_ascii_lowercase().as_bytes());
    Ok(SigningKey::from_bytes(&seed))
}

fn encode(list: &[Seeder]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(list.len() * ENTRY_LEN);
    for seeder in list {
        bytes.extend_from_slice(&seeder.endpoint);
        bytes.extend_from_slice(&seeder.announced.to_be_bytes());
        let addr = seeder
            .addr
            .unwrap_or(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));
        bytes.extend_from_slice(&addr.ip().octets());
        bytes.extend_from_slice(&addr.port().to_be_bytes());
    }
    bytes
}

fn decode(bytes: &[u8]) -> Vec<Seeder> {
    bytes
        .as_chunks::<ENTRY_LEN>()
        .0
        .iter()
        .map(|entry| {
            let endpoint: [u8; 32] = entry[..32].try_into().expect("32-byte endpoint ID");
            let announced = u64::from_be_bytes(entry[32..40].try_into().expect("8-byte time"));
            let ip = Ipv4Addr::new(entry[40], entry[41], entry[42], entry[43]);
            let port = u16::from_be_bytes([entry[44], entry[45]]);
            let addr = (!ip.is_unspecified() && port != 0).then(|| SocketAddrV4::new(ip, port));
            Seeder {
                endpoint,
                announced,
                addr,
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "directory_tests.rs"]
mod tests;
