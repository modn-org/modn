//! `modn catalog announce`: sign the record that names the hosts of a
//! catalog and store it on the Mainline DHT under the catalog key.

use super::keys::{encoded_public, load_secret_outside, require_directory};
use super::{published_view, read_signature, SIGNATURE_FILE};
use crate::catalog_dht::CatalogDht;
use anyhow::{anyhow, bail, Context, Result};
use minisign::PublicKey;
use modn_core::buckets::{
    verify_catalog, CatalogHost, CatalogPublicKey, CatalogRecord, ZipCatalogSource, RECORD_LIFETIME,
};
use serde_json::json;
use std::path::Path;
use std::time::SystemTime;

/// The bytes before the Ed25519 seed in a decrypted minisign secret key:
/// the algorithm, KDF and checksum identifiers, the salt, the KDF limits
/// and the key number.
const SEED_OFFSET: usize = 62;

pub(super) fn run(
    root: &Path,
    key_path: &Path,
    password_env: Option<&str>,
    origins: &[String],
    json_output: bool,
) -> Result<()> {
    require_directory(root, "catalog directory")?;
    let hosts = origins
        .iter()
        .map(|origin| parse_origin(origin))
        .collect::<Result<Vec<_>>>()?;
    let secret = load_secret_outside(root, key_path, password_env)?;
    let public = PublicKey::from_secret_key(&secret)
        .map_err(|_| anyhow!("secret key does not contain its public key"))?;
    let key = CatalogPublicKey::parse(&encoded_public(&public)?)?;
    let (view, staging) = published_view(root, false)?;
    let signature = read_signature(&root.join(SIGNATURE_FILE))?;
    let verified = verify_catalog(&view, &key, &signature).with_context(|| {
        format!(
            "catalog {} does not verify with key {}; sign it before you announce it",
            root.display(),
            key.key_id()
        )
    })?;
    drop(staging);
    let secret_bytes = secret.to_bytes();
    let seed: [u8; 32] = secret_bytes
        .get(SEED_OFFSET..SEED_OFFSET + 32)
        .and_then(|seed| seed.try_into().ok())
        .ok_or_else(|| anyhow!("the secret key is malformed"))?;
    let digest = verified.statement.digest().as_str().to_owned();
    let record = CatalogRecord::sign(&seed, &digest, &hosts, SystemTime::now())?;
    CatalogDht::new()?.publish(&key, record.bytes())?;
    let days = RECORD_LIFETIME.as_secs() / 86_400;
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "catalog": verified.statement.name(),
                "fingerprint": key.key_id().to_string(),
                "key": key.to_line(),
                "digest": digest,
                "origins": hosts,
                "lifetime_days": days,
            }))?
        );
    } else {
        println!(
            "Announced catalog {} at {} with {} hosts under key {}.",
            verified.statement.name(),
            digest,
            hosts.len(),
            key.key_id()
        );
        println!(
            "Users follow it with: modn bucket sync <name> --key {}",
            key.to_line()
        );
        println!(
            "Announce again after you move a host, and within {days} days; DHT nodes drop a record about two hours after its last store unless someone republishes it."
        );
    }
    Ok(())
}

fn parse_origin(text: &str) -> Result<CatalogHost> {
    if ZipCatalogSource::selects(text) {
        return Ok(CatalogHost::zip(text.to_owned()));
    }
    let Some((remote, revision)) = text.rsplit_once('#') else {
        bail!("a host is a catalog ZIP that ends in .zip, or a Git remote as <remote>#<revision>: {text}");
    };
    if remote.is_empty() || revision.is_empty() {
        bail!("a Git host needs a remote and a revision: {text}");
    }
    Ok(CatalogHost::git(remote.to_owned(), revision.to_owned()))
}
