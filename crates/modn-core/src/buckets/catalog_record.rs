//! The signed pkarr record that names where a catalog lives.
//!
//! An author signs the record with the Ed25519 key inside the catalog
//! minisign key and stores it on the Mainline DHT under that key. The record
//! holds one TXT resource record named `_modn` with the strings `v=1`,
//! `digest=blake3:<hex>` and one `zip=<url>` or `git=<remote>#<revision>`
//! string per catalog host, the primary host first.
//!
//! DHT nodes drop a record about two hours after its last store, so a
//! record must be stored again to stay findable. Modn accepts a record for
//! [`RECORD_LIFETIME`] after its signed timestamp; after that the author
//! must announce a new record.

use super::mirrors::CatalogHost;
use super::signature::CatalogPublicKey;
use crate::error::{coded, ErrorCode};
use anyhow::{anyhow, bail, Context, Result};
use pkarr::dns::rdata::{RData, TXT};
use pkarr::dns::Name;
use pkarr::{Keypair, PublicKey, SignedPacket, Timestamp};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The DNS name of the catalog record inside the signed packet.
pub const RECORD_NAME: &str = "_modn";

/// How long Modn accepts a record after its signed timestamp.
pub const RECORD_LIFETIME: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// The most catalog hosts that one record names.
pub const MAX_RECORD_ORIGINS: usize = 8;

/// How far a record timestamp may lie ahead of the local clock.
const CLOCK_SKEW: Duration = Duration::from_secs(60 * 60);

const RECORD_TTL: u32 = 3600;
const PUBLIC_KEY_LENGTH: usize = 32;

/// A verified catalog record.
#[derive(Clone, Debug)]
pub struct CatalogRecord {
    digest: String,
    origins: Vec<CatalogHost>,
    signed_at: SystemTime,
    bytes: Vec<u8>,
}

impl CatalogRecord {
    /// Sign a record for the catalog with `digest`, served by `origins`, at
    /// `signed_at`. `seed` is the Ed25519 secret seed of the catalog key.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid digest, no host or too many hosts, a
    /// host string that does not fit a TXT string, or a record that exceeds
    /// the 1000-byte DHT limit.
    pub fn sign(
        seed: &[u8; 32],
        digest: &str,
        origins: &[CatalogHost],
        signed_at: SystemTime,
    ) -> Result<Self> {
        check_digest(digest)?;
        check_origin_count(origins.len())?;
        let micros = signed_at
            .duration_since(UNIX_EPOCH)
            .context("the record time is before 1970")?
            .as_micros();
        let micros = u64::try_from(micros).context("the record time is too far ahead")?;
        let mut strings = vec!["v=1".to_owned(), format!("digest={digest}")];
        strings.extend(origins.iter().map(origin_string));
        let mut txt = TXT::new();
        for string in &strings {
            txt.add_string(string)
                .map_err(|error| anyhow!("a record string is too long: {error}"))?;
        }
        let name = Name::new(RECORD_NAME).map_err(|error| anyhow!("record name: {error}"))?;
        let packet = SignedPacket::builder()
            .txt(name, txt, RECORD_TTL)
            .timestamp(Timestamp::from(micros))
            .sign(&Keypair::from_secret_key(seed))
            .map_err(|error| anyhow!("cannot sign the catalog record: {error}"))?;
        Ok(Self {
            digest: digest.to_owned(),
            origins: origins.to_vec(),
            signed_at,
            bytes: packet.as_bytes().to_vec(),
        })
    }

    /// Verify `bytes` as the record of `key` at time `now`.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::CatalogRecordInvalid`] when another key signed
    /// the record, its signature is invalid, it is malformed, or it is older
    /// than [`RECORD_LIFETIME`].
    pub fn verify(bytes: &[u8], key: &CatalogPublicKey, now: SystemTime) -> Result<Self> {
        Self::parse(bytes, key, now).map_err(|error| {
            coded(
                ErrorCode::CatalogRecordInvalid,
                format!(
                    "the signed record of catalog key {} was refused: {error:#}",
                    key.key_id()
                ),
            )
        })
    }

    fn parse(bytes: &[u8], key: &CatalogPublicKey, now: SystemTime) -> Result<Self> {
        let expected = key.ed25519();
        let (signer, payload) = bytes
            .split_first_chunk::<PUBLIC_KEY_LENGTH>()
            .ok_or_else(|| anyhow!("the record is truncated"))?;
        if *signer != expected {
            bail!("another key signed the record");
        }
        let public = PublicKey::try_from(&expected).map_err(|error| anyhow!("{error}"))?;
        let packet =
            SignedPacket::from_relay_payload(&public, &bytes::Bytes::copy_from_slice(payload))
                .map_err(|error| anyhow!("the record signature is invalid: {error}"))?;
        let signed_at = UNIX_EPOCH + Duration::from_micros(packet.timestamp().as_u64());
        if signed_at > now + CLOCK_SKEW {
            bail!("the record is dated in the future");
        }
        if now.duration_since(signed_at).unwrap_or_default() > RECORD_LIFETIME {
            bail!(
                "the record expired; it was signed more than {} days ago, and the author must announce it again",
                RECORD_LIFETIME.as_secs() / 86_400
            );
        }
        let mut version = None;
        let mut digest = None;
        let mut origins = Vec::new();
        for record in packet.resource_records(RECORD_NAME) {
            let RData::TXT(txt) = &record.rdata else {
                continue;
            };
            for (name, value) in txt.iter_raw() {
                let value = std::str::from_utf8(value.unwrap_or_default())
                    .context("a record value is not UTF-8")?;
                match name {
                    b"v" => version = Some(value.to_owned()),
                    b"digest" => digest = Some(value.to_owned()),
                    b"zip" => origins.push(CatalogHost::zip(value.to_owned())),
                    b"git" => {
                        let (remote, revision) = value
                            .rsplit_once('#')
                            .ok_or_else(|| anyhow!("a git host has no #revision"))?;
                        origins.push(CatalogHost::git(remote.to_owned(), revision.to_owned()));
                    }
                    _ => {}
                }
            }
        }
        if version.as_deref() != Some("1") {
            bail!("the record has no supported v=1 entry");
        }
        let digest = digest.ok_or_else(|| anyhow!("the record names no digest"))?;
        check_digest(&digest)?;
        check_origin_count(origins.len())?;
        for origin in &origins {
            origin
                .validate_source()
                .with_context(|| format!("invalid catalog host {}", origin.label()))?;
        }
        Ok(Self {
            digest,
            origins,
            signed_at,
            bytes: bytes.to_vec(),
        })
    }

    /// The `blake3:<hex>` digest of the catalog revision.
    #[must_use]
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// The catalog hosts, the primary host first.
    #[must_use]
    pub fn origins(&self) -> &[CatalogHost] {
        &self.origins
    }

    /// The signed time of the record.
    #[must_use]
    pub fn signed_at(&self) -> SystemTime {
        self.signed_at
    }

    /// The signed record bytes: the public key, the signature, the
    /// timestamp and the DNS packet.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

fn origin_string(host: &CatalogHost) -> String {
    match host {
        CatalogHost::Zip { url } => format!("zip={url}"),
        CatalogHost::Git { remote, revision } => format!("git={remote}#{revision}"),
    }
}

fn check_digest(digest: &str) -> Result<()> {
    let valid = digest.strip_prefix("blake3:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    });
    if !valid {
        bail!("a catalog digest is blake3: and 64 lowercase hexadecimal digits");
    }
    Ok(())
}

fn check_origin_count(count: usize) -> Result<()> {
    if count == 0 {
        bail!("the record names no catalog host");
    }
    if count > MAX_RECORD_ORIGINS {
        bail!("a record names at most {MAX_RECORD_ORIGINS} catalog hosts");
    }
    Ok(())
}

#[cfg(test)]
#[path = "catalog_record_tests.rs"]
mod tests;
