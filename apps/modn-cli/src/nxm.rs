use anyhow::{bail, Context, Result};
use modn_core::acquisition::{NexusDownloadGrant, NexusGameDomain};
use modn_core::game_modules::{available_games, nexus_domain, ModuleSelection};
use modn_core::manager_roots::ManagerRoots;
use std::fmt;
use std::path::Path;

const MAX_ID: u64 = 9_999_999_999;

#[derive(Clone)]
pub(super) struct NxmLink {
    pub(super) file: (NexusGameDomain, u64, u64),
    pub(super) grant: NexusDownloadGrant,
}

impl fmt::Debug for NxmLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NxmLink { <redacted> }")
    }
}

#[derive(Clone)]
pub(super) struct DirectLink {
    pub(super) file: (NexusGameDomain, u64, u64),
    pub(super) grant: Option<NexusDownloadGrant>,
}

impl fmt::Debug for DirectLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DirectLink { <redacted> }")
    }
}

pub(super) fn parse_all(values: &[String], now: u64) -> Result<Vec<NxmLink>> {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            parse(value, now).with_context(|| format!("invalid --nxm link {}", index + 1))
        })
        .collect()
}

pub(super) fn parse(value: &str, now: u64) -> Result<NxmLink> {
    let (file, grant) = parse_link(value, now, true)?;
    Ok(NxmLink {
        file,
        grant: grant.expect("a required grant was parsed"),
    })
}

pub(super) fn parse_direct(value: &str, now: u64) -> Result<DirectLink> {
    let (file, grant) = parse_link(value, now, false)?;
    Ok(DirectLink { file, grant })
}

fn parse_link(
    value: &str,
    now: u64,
    require_grant: bool,
) -> Result<((NexusGameDomain, u64, u64), Option<NexusDownloadGrant>)> {
    if value
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        bail!("{} contains whitespace or control characters", hidden());
    }
    let Some(rest) = value.strip_prefix("nxm://") else {
        bail!("{} must start with nxm://", hidden());
    };
    if rest.contains('#') {
        bail!("{} must not contain a fragment", hidden());
    }
    let (authority, remainder) = rest.split_once('/').unwrap_or((rest, ""));
    if authority.contains('@') {
        bail!("{} must not contain user information", hidden());
    }
    if authority.contains(':') {
        bail!("{} must not contain a port", hidden());
    }
    let Ok(game_domain) = NexusGameDomain::new(authority) else {
        bail!("{} has an invalid game domain", hidden());
    };
    let (path, query) = remainder.split_once('?').unwrap_or((remainder, ""));
    let mut segments = path.split('/');
    let (Some("mods"), Some(mod_text), Some("files"), Some(file_text)) = (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) else {
        bail!(
            "{} must use the path /mods/<mod_id>/files/<file_id>",
            hidden()
        );
    };
    if segments.next().is_some() {
        bail!(
            "{} must use the path /mods/<mod_id>/files/<file_id>",
            hidden()
        );
    }
    let mod_id =
        parse_id(mod_text).with_context(|| format!("{} has an invalid mod ID", hidden()))?;
    let file_id =
        parse_id(file_text).with_context(|| format!("{} has an invalid file ID", hidden()))?;
    let label = format!("nxm link for mod {mod_id} file {file_id}");

    if query.is_empty() {
        if require_grant {
            bail!("{label} is missing the key and expires parameters");
        }
        return Ok(((game_domain, mod_id, file_id), None));
    }
    let mut key = None;
    let mut expires = None;
    let mut user_id = None;
    for pair in query.split('&') {
        let Some((name, value)) = pair.split_once('=') else {
            bail!("{label} has an invalid query parameter");
        };
        match name {
            "key" => {
                if key.replace(value).is_some() {
                    bail!("{label} repeats the key parameter");
                }
            }
            "expires" => {
                let Some(seconds) = parse_number(value) else {
                    bail!("{label} has an invalid expires parameter");
                };
                if expires.replace(seconds).is_some() {
                    bail!("{label} repeats the expires parameter");
                }
            }
            "user_id" => {
                if parse_number(value).is_none() || user_id.replace(value).is_some() {
                    bail!("{label} has an invalid or repeated user_id parameter");
                }
            }
            _ => bail!("{label} has an unknown query parameter"),
        }
    }
    let Some(key) = key else {
        bail!("{label} is missing the key parameter");
    };
    let Some(expires) = expires else {
        bail!("{label} is missing the expires parameter");
    };
    if expires <= now {
        bail!("{label} has expired; get a new link from Nexus");
    }
    let grant = NexusDownloadGrant::new(key, expires)
        .with_context(|| format!("{label} has an invalid key"))?;
    Ok(((game_domain, mod_id, file_id), Some(grant)))
}

pub(super) fn games_for_domain(roots: &ManagerRoots, domain: &str) -> Result<Vec<String>> {
    let mut games = Vec::new();
    for game in candidate_games(roots)? {
        if declared_domain(roots, &game).as_deref() == Some(domain) {
            games.push(game);
        }
    }
    Ok(games)
}

pub(super) fn declared_domain(roots: &ManagerRoots, game: &str) -> Option<String> {
    let selection = ModuleSelection::resolve(roots, game).ok()?;
    nexus_domain(&selection)
        .ok()
        .flatten()
        .map(|domain| domain.as_str().to_owned())
}

fn candidate_games(roots: &ManagerRoots) -> Result<Vec<String>> {
    let mut games = available_games(roots)?;
    if let Some(directory) = roots.development_modules() {
        if let Some(game) = development_game(directory) {
            games.push(game);
        }
    }
    if let Some(base) = roots.development_module_base() {
        if let Ok(entries) = std::fs::read_dir(base) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                games.push(name);
            }
        }
    }
    games.sort();
    games.dedup();
    Ok(games)
}

fn development_game(directory: &Path) -> Option<String> {
    let text = std::fs::read_to_string(directory.join("module.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value.get("game_id")?.as_str().map(str::to_owned)
}

fn hidden() -> &'static str {
    "the nxm link (contents hidden)"
}

fn parse_number(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn parse_id(value: &str) -> Option<u64> {
    parse_number(value).filter(|id| (1..=MAX_ID).contains(id))
}

mod resolve;
#[cfg(test)]
mod tests;

pub(super) use resolve::{run, NxmCommand};
