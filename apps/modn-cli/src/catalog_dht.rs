use anyhow::{anyhow, Context, Result};
use modn_core::buckets::{catalog_dht_bootstrap, test_dht_request_timeout, CatalogPublicKey};
use pkarr::errors::ResolveError;
use pkarr::{Client, PublicKey, ResolvePolicy, SignedPacket};
use std::time::Duration;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Mainline binds port 6881 on every address by default. On Windows a node
/// bound to 127.0.0.1:6881 then takes the replies to this client, so the
/// client takes a free port.
const EPHEMERAL_PORT: u16 = 0;

pub(crate) struct CatalogDht {
    client: Client,
    runtime: tokio::runtime::Runtime,
}

impl CatalogDht {
    pub(crate) fn new() -> Result<Self> {
        Self::with_bootstrap(catalog_dht_bootstrap())
    }

    fn with_bootstrap(bootstrap: Option<Vec<String>>) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .context("start the DHT runtime")?;
        let mut builder = Client::builder();
        builder
            .no_relays()
            .dht_request_timeout(test_dht_request_timeout().unwrap_or(REQUEST_TIMEOUT))
            .dht(|config| {
                config.port = Some(EPHEMERAL_PORT);
                config
            });
        if let Some(nodes) = bootstrap {
            builder.bootstrap(&nodes);
        }
        let client = {
            let _guard = runtime.enter();
            builder
                .build()
                .map_err(|error| anyhow!("cannot start the DHT client: {error}"))?
        };
        Ok(Self { client, runtime })
    }

    pub(crate) fn resolve(&self, key: &CatalogPublicKey) -> Result<Option<Vec<u8>>> {
        let public = public_key(key)?;
        match self
            .runtime
            .block_on(self.client.resolve(&public, ResolvePolicy::NetworkOnly))
        {
            Ok(packet) => Ok(Some(packet.as_bytes().to_vec())),
            Err(ResolveError::NotFound) => Ok(None),
            Err(error) => Err(anyhow!("the DHT lookup failed: {error}")),
        }
    }

    pub(crate) fn publish(&self, key: &CatalogPublicKey, bytes: &[u8]) -> Result<()> {
        let public = public_key(key)?;
        let payload = bytes
            .get(32..)
            .ok_or_else(|| anyhow!("the record is truncated"))?;
        let packet = SignedPacket::from_relay_payload(&public, &payload.to_vec().into())
            .map_err(|error| anyhow!("the record signature is invalid: {error}"))?;
        self.runtime
            .block_on(self.client.publish(&packet))
            .map_err(|error| anyhow!("the DHT did not store the record: {error}"))?;
        Ok(())
    }
}

fn public_key(key: &CatalogPublicKey) -> Result<PublicKey> {
    PublicKey::try_from(&key.ed25519()).map_err(|error| anyhow!("invalid catalog key: {error}"))
}

#[cfg(test)]
#[path = "catalog_dht_tests.rs"]
mod tests;
