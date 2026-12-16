//! The seeders of an archive, found on the Mainline DHT by its BLAKE3 pin.
//!
//! iroh finds endpoints, not content, and a DHT peer announcement carries only
//! an IP address and port. Each pin therefore has one BEP 44 mutable item
//! whose key Modn derives from the pin, so anyone who knows the pin can read
//! and write it. The item lists the endpoint ID, the time of the last
//! announcement and one direct address of each seeder. A list entry is only a
//! hint: Modn verifies every downloaded chunk against the pin, so a forged
//! entry costs one failed dial. A seeder refreshes its entry while it runs and
//! withdraws it when it stops; an entry older than [`ANNOUNCE_TTL`] is ignored.

use anyhow::{anyhow, bail, Result};
use mainline::async_dht::AsyncDht;
use mainline::errors::PutMutableError;
use mainline::{Dht, MutableItem, SigningKey};
use modn_core::buckets::{catalog_dht_bootstrap, test_dht_request_timeout};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

/// How long an announcement counts after its last refresh.
pub(crate) const ANNOUNCE_TTL: Duration = Duration::from_secs(60 * 60);
const DERIVE_CONTEXT: &str = "modn 2026-11 seeders of a BLAKE3 archive pin v1";
const ENTRY_LEN: usize = 32 + 8 + 6;
/// The most entries that fit in the 1000-byte value of a mutable item.
const MAX_ENTRIES: usize = 20;
/// The clock skew that an announcement may run ahead of this PC.
const CLOCK_SKEW_SECONDS: u64 = 60;
const PUT_ATTEMPTS: usize = 3;

/// One seeder of one archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seeder {
    /// The iroh endpoint ID.
    pub(crate) endpoint: [u8; 32],
    /// Seconds since the Unix epoch of the last announcement.
    pub(crate) announced: u64,
    /// A direct address, when the seeder knows one.
    pub(crate) addr: Option<SocketAddrV4>,
}

impl Seeder {
    fn live(&self, now: u64) -> bool {
        self.announced <= now + CLOCK_SKEW_SECONDS
            && now.saturating_sub(self.announced) <= ANNOUNCE_TTL.as_secs()
    }
}

/// A Mainline DHT client for seeder lists.
pub(crate) struct PinDirectory {
    dht: AsyncDht,
}

impl PinDirectory {
    /// A client on the public DHT, or on the test DHT of a test build.
    pub(crate) async fn new() -> Result<Self> {
        Self::with_bootstrap(catalog_dht_bootstrap()).await
    }

    pub(crate) async fn with_bootstrap(bootstrap: Option<Vec<String>>) -> Result<Self> {
        let mut builder = Dht::builder();
        builder.port(0);
        if let Some(timeout) = test_dht_request_timeout() {
            builder.request_timeout(timeout);
        }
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

    /// The live seeders of `pin` at `now`.
    pub(crate) async fn lookup(&self, pin: &str, now: u64) -> Result<Vec<Seeder>> {
        let key = signing_key(pin)?;
        Ok(self
            .dht
            .get_mutable_most_recent(key.verifying_key().as_bytes(), None)
            .await
            .map(|item| decode(item.value()))
            .unwrap_or_default()
            .into_iter()
            .filter(|seeder| seeder.live(now))
            .collect())
    }

    /// Add or refresh `seeder` in the list of `pin`, dropping stale entries.
    pub(crate) async fn announce(&self, pin: &str, seeder: &Seeder) -> Result<()> {
        self.update(pin, |list| {
            list.retain(|entry| entry.endpoint != seeder.endpoint && entry.live(seeder.announced));
            list.insert(0, seeder.clone());
            list.truncate(MAX_ENTRIES);
        })
        .await
    }

    /// Remove `endpoint` from the list of `pin`.
    pub(crate) async fn withdraw(&self, pin: &str, endpoint: &[u8; 32]) -> Result<()> {
        self.update(pin, |list| list.retain(|entry| entry.endpoint != *endpoint))
            .await
    }

    async fn update(&self, pin: &str, change: impl Fn(&mut Vec<Seeder>)) -> Result<()> {
        let key = signing_key(pin)?;
        let public = *key.verifying_key().as_bytes();
        for _ in 0..PUT_ATTEMPTS {
            let current = self.dht.get_mutable_most_recent(&public, None).await;
            let (mut list, seq, cas) = match &current {
                Some(item) => (decode(item.value()), item.seq() + 1, Some(item.seq())),
                None => (Vec::new(), 1, None),
            };
            change(&mut list);
            let item = MutableItem::new(key.clone(), &encode(&list), seq, None);
            match self.dht.put_mutable(item, cas).await {
                Ok(_) => return Ok(()),
                Err(PutMutableError::Concurrency(_)) => {}
                Err(error) => bail!("the DHT did not store the seeder list: {error}"),
            }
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
