//! `modn bucket sync` for a catalog that the user follows by signer key.
//!
//! The sync is offline-first. It tries the registered hosts first. Only
//! when every registered host fails to fetch does it look up the signed
//! record of the key on the Mainline DHT and fetch the hosts the record
//! names, with the record digest. The registration moves to those hosts only
//! after the fetched catalog verifies, and `BucketStore` stores the followed
//! key atomically under the sync lock during publication, so a failed or
//! interrupted sync keeps the previous state and never leaves a registration
//! without its key.

use super::{classify_source, emit_report, sync_value, CatalogKind};
use crate::catalog_dht::CatalogDht;
use anyhow::{bail, Context, Result};
use modn_core::buckets::{
    BucketStore, CatalogExpectation, CatalogPublicKey, CatalogRecord, FollowedCatalog, OriginSource,
};
use modn_core::error::{code_of, coded, ErrorCode};
use serde_json::Value;
use std::path::Path;
use std::time::SystemTime;

/// The options of one followed sync.
pub(super) struct Request<'a> {
    pub(super) name: &'a str,
    pub(super) source: Option<&'a str>,
    pub(super) revision: Option<&'a str>,
    pub(super) key: Option<&'a str>,
    pub(super) republish: Option<bool>,
}

pub(super) fn sync(store: &BucketStore, request: &Request<'_>, json: bool) -> Result<Value> {
    let name = request.name;
    let previous = store.followed_catalog(name)?;
    let registered = store.zip_revision(name)?.is_some() || store.git_revision(name)?.is_some();
    let mut followed = followed_state(previous.as_ref(), registered, name, request.key)?;
    if let Some(republish) = request.republish {
        followed.republish = republish;
    }
    sync_followed(store, request, &mut followed, registered, json)
}

fn sync_followed(
    store: &BucketStore,
    request: &Request<'_>,
    followed: &mut FollowedCatalog,
    registered: bool,
    json: bool,
) -> Result<Value> {
    let name = request.name;
    let key = followed.key.clone();
    let mut dht = None;
    let mut value = None;
    if registered || request.source.is_some() {
        let kind = classify_source(store, name, request.source, request.revision)?.kind;
        let expected = CatalogExpectation::FollowedKey {
            key: key.clone(),
            digest: None,
        };
        let mut next = followed.clone();
        if request.source.is_some() {
            next.origin_source = OriginSource::Registration;
        }
        match sync_value(store, name, kind, Some(&expected), None, Some(&next), json) {
            Ok(synced) => {
                *followed = next;
                value = Some(synced);
            }
            Err(error) if code_of(&error) == Some(ErrorCode::CatalogUnreachable) => {
                emit_report(
                    &format!(
                        "No registered host of catalog {name} answered; looking up the signed record of key {} on the DHT.",
                        key.key_id()
                    ),
                    json,
                );
            }
            Err(error) => return Err(error),
        }
    }
    let mut value = match value {
        Some(value) => value,
        None => {
            let client = dht.insert(CatalogDht::new()?);
            let record = lookup(client, name, &key, registered)?;
            let mut next = followed.clone();
            next.origin_source = OriginSource::Dht;
            next.record = Some(record.bytes().to_vec());
            let value = sync_from_record(store, name, &key, &record, &next, registered, json)?;
            *followed = next;
            value
        }
    };
    if followed.republish {
        let before_record = followed.record.clone();
        republish(&mut dht, name, followed, json);
        if followed.record != before_record {
            store.save_followed_catalog(name, followed)?;
        }
    }
    value["followed_key"] = serde_json::json!(key.key_id().to_string());
    value["origin_source"] = serde_json::to_value(followed.origin_source)?;
    value["republish"] = serde_json::json!(followed.republish);
    Ok(value)
}

/// The stored followed state, or a new one for `key`.
fn followed_state(
    stored: Option<&FollowedCatalog>,
    registered: bool,
    name: &str,
    key: Option<&str>,
) -> Result<FollowedCatalog> {
    let requested = key.map(parse_key).transpose()?;
    match (stored, requested) {
        (Some(followed), Some(requested)) if registered && followed.key != requested => bail!(
            "catalog {name} follows key {}; remove the bucket before you follow key {}",
            followed.key.key_id(),
            requested.key_id()
        ),
        (Some(_), Some(key)) if !registered => Ok(FollowedCatalog::new(key)),
        (Some(followed), _) => Ok(followed.clone()),
        (None, Some(key)) => Ok(FollowedCatalog::new(key)),
        (None, None) => bail!("catalog {name} follows no signer key"),
    }
}

fn parse_key(text: &str) -> Result<CatalogPublicKey> {
    let path = Path::new(text);
    if path.is_file() {
        let contents = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read the key file {}", path.display()))?;
        return CatalogPublicKey::parse(&contents);
    }
    CatalogPublicKey::parse(text)
}

/// The verified record of `key` from the DHT.
fn lookup(
    dht: &CatalogDht,
    name: &str,
    key: &CatalogPublicKey,
    registered: bool,
) -> Result<CatalogRecord> {
    let kept = if registered {
        " The previous registration and catalog were kept."
    } else {
        ""
    };
    let bytes = match dht.resolve(key) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            return Err(coded(
                ErrorCode::CatalogUnreachable,
                format!(
                    "catalog {name} could not be synced: the DHT holds no record of key {}.{kept}",
                    key.key_id()
                ),
            ))
        }
        Err(error) => {
            return Err(coded(
                ErrorCode::CatalogUnreachable,
                format!("catalog {name} could not be synced: {error:#}.{kept}"),
            ))
        }
    };
    CatalogRecord::verify(&bytes, key, SystemTime::now())
}

/// Sync `name` from the hosts of `record`, with the record digest.
///
/// A registered catalog keeps its live registration until the sync verifies,
/// because the sync reads the record hosts directly instead of writing them.
fn sync_from_record(
    store: &BucketStore,
    name: &str,
    key: &CatalogPublicKey,
    record: &CatalogRecord,
    followed: &FollowedCatalog,
    registered: bool,
    json: bool,
) -> Result<Value> {
    let expected = CatalogExpectation::FollowedKey {
        key: key.clone(),
        digest: Some(record.digest().to_owned()),
    };
    let origins = record.origins();
    if registered {
        let kind = registered_kind(store, name)?;
        let zip = matches!(kind, CatalogKind::Zip(_));
        let primary = origins
            .iter()
            .find(|host| {
                if zip {
                    host.zip_source().is_some()
                } else {
                    host.git_source().is_some()
                }
            })
            .context("the signed record names no host of the registered source kind")?;
        let value = sync_value(
            store,
            name,
            kind,
            Some(&expected),
            Some(origins),
            Some(followed),
            json,
        )?;
        emit_report(
            &format!(
                "Moved catalog {name} to {}, which the signed record of key {} names.",
                primary.label(),
                key.key_id()
            ),
            json,
        );
        return Ok(value);
    }
    let mut failures = Vec::new();
    for host in origins {
        let kind = match (host.zip_source(), host.git_source()) {
            (Some(source), _) => CatalogKind::Zip(Some(source)),
            (None, Some(source)) => CatalogKind::Git(Some(source)),
            (None, None) => continue,
        };
        match sync_value(
            store,
            name,
            kind,
            Some(&expected),
            None,
            Some(followed),
            json,
        ) {
            Ok(value) => return Ok(value),
            Err(error) if code_of(&error) == Some(ErrorCode::CatalogUnreachable) => {
                failures.push(format!("{error:#}"));
            }
            Err(error) => return Err(error),
        }
    }
    Err(coded(
        ErrorCode::CatalogUnreachable,
        format!(
            "catalog {name} could not be fetched from any host of its signed record:
{}",
            failures.join(
                "
"
            )
        ),
    ))
}

/// The source kind of the registered catalog `name`.
fn registered_kind(store: &BucketStore, name: &str) -> Result<CatalogKind> {
    if store.zip_revision(name)?.is_some() {
        return Ok(CatalogKind::Zip(None));
    }
    if store.git_revision(name)?.is_some() {
        return Ok(CatalogKind::Git(None));
    }
    bail!("bucket is not registered: {name}")
}

/// Store the signed record of the followed key on the DHT again, unchanged.
/// A newer valid record on the DHT replaces the stored one first. A failure
/// is a warning; the sync result stands.
fn republish(dht: &mut Option<CatalogDht>, name: &str, followed: &mut FollowedCatalog, json: bool) {
    let result = (|| -> Result<bool> {
        if dht.is_none() {
            *dht = Some(CatalogDht::new()?);
        }
        let Some(client) = dht.as_ref() else {
            return Ok(false);
        };
        let now = SystemTime::now();
        let stored = followed
            .record
            .as_deref()
            .and_then(|bytes| CatalogRecord::verify(bytes, &followed.key, now).ok());
        if let Some(bytes) = client.resolve(&followed.key)? {
            if let Ok(latest) = CatalogRecord::verify(&bytes, &followed.key, now) {
                if stored
                    .as_ref()
                    .is_none_or(|stored| latest.signed_at() > stored.signed_at())
                {
                    followed.record = Some(bytes);
                }
            }
        }
        let Some(bytes) = followed.record.as_deref() else {
            return Ok(false);
        };
        CatalogRecord::verify(bytes, &followed.key, now)?;
        client.publish(&followed.key, bytes)?;
        Ok(true)
    })();
    let line = match result {
        Ok(true) => format!(
            "Republished the signed record of key {} for catalog {name}.",
            followed.key.key_id()
        ),
        Ok(false) => format!("Catalog {name} has no signed record to republish yet."),
        Err(error) => {
            format!("warning: the record of catalog {name} was not republished: {error:#}")
        }
    };
    emit_report(&line, json);
}
