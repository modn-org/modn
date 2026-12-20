use crate::config::{identifier, Config};
use anyhow::{bail, Result};

pub(super) fn game_identifier(value: &str) -> Result<()> {
    identifier(value)?;
    if value.contains(['/', '.']) {
        bail!("game_id must be a single identifier");
    }
    Ok(())
}

pub(super) fn operation_id(value: &str) -> Result<()> {
    identifier(value)?;
    if value.contains('/') {
        bail!("operation must be one history ID");
    }
    Ok(())
}

pub(super) fn profile_name(value: &str) -> Result<&str> {
    identifier(value)?;
    if value.contains(['/', '.']) {
        bail!("profile must be a single profile name");
    }
    Ok(value)
}

pub(super) fn catalog_selector(config: &Config, selector: &str, game: &str) -> Result<()> {
    identifier(selector)?;
    let parts: Vec<&str> = selector.split('/').collect();
    let [bucket, selector_game, mod_id] = parts[..] else {
        bail!("mod must be a qualified bucket/game/mod selector");
    };
    if selector_game != game || mod_id.is_empty() || mod_id.contains('.') {
        bail!("mod must name a package of game_id");
    }
    if !config.bucket_allowed(bucket) {
        bail!(
            "bucket {bucket} is not allowed; the operator names community buckets with --allow-bucket"
        );
    }
    Ok(())
}
