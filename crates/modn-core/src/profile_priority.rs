use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

const CLAIMS_IN_PRIORITY_ORDER: &str = "SELECT claim.root, claim.path_key, claim.relative_path,
            claim.package_id, claim.archive_entry, claim.blake3, claim.bytes, member.priority
     FROM file_claims claim
     JOIN profile_packages member ON member.package_id = claim.package_id
     WHERE claim.game_path=?1 AND member.profile_id=?2 AND member.enabled=1
       AND (?3 IS NULL OR (claim.root=?3 AND claim.path_key=?4))
     ORDER BY claim.root, claim.path_key, member.priority DESC, claim.package_id";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PriorityClaim {
    pub(crate) root: String,
    pub(crate) path_key: String,
    pub(crate) relative_path: String,
    pub(crate) package_id: String,
    pub(crate) archive_entry: String,
    pub(crate) blake3: String,
    pub(crate) bytes: u64,
    pub(crate) priority: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PathClaims {
    pub(crate) root: String,
    pub(crate) path_key: String,
    pub(crate) claims: Vec<PriorityClaim>,
}

impl PathClaims {
    pub(crate) fn winner(&self) -> &PriorityClaim {
        self.claims
            .first()
            .expect("a path group holds at least one claim")
    }
}

pub(crate) fn profile_paths(
    connection: &Connection,
    game_path: &str,
    profile_id: &str,
) -> Result<Vec<PathClaims>> {
    let claims = read(connection, game_path, profile_id, None)?;
    let mut paths: Vec<PathClaims> = Vec::new();
    for claim in claims {
        match paths.last_mut() {
            Some(path) if path.root == claim.root && path.path_key == claim.path_key => {
                path.claims.push(claim);
            }
            _ => paths.push(PathClaims {
                root: claim.root.clone(),
                path_key: claim.path_key.clone(),
                claims: vec![claim],
            }),
        }
    }
    Ok(paths)
}

pub(crate) fn active_path_claims(
    connection: &Connection,
    game_path: &str,
    root: &str,
    path_key: &str,
) -> Result<Vec<PriorityClaim>> {
    let active: Option<String> = connection
        .query_row(
            "SELECT id FROM profiles WHERE game_path=?1 AND active=1",
            [game_path],
            |row| row.get(0),
        )
        .optional()?;
    let Some(profile_id) = active else {
        return Ok(Vec::new());
    };
    read(connection, game_path, &profile_id, Some((root, path_key)))
}

fn read(
    connection: &Connection,
    game_path: &str,
    profile_id: &str,
    path: Option<(&str, &str)>,
) -> Result<Vec<PriorityClaim>> {
    let mut statement = connection.prepare_cached(CLAIMS_IN_PRIORITY_ORDER)?;
    let (root, path_key) = path.unzip();
    let rows = statement
        .query_map(params![game_path, profile_id, root, path_key], |row| {
            Ok(PriorityClaim {
                root: row.get(0)?,
                path_key: row.get(1)?,
                relative_path: row.get(2)?,
                package_id: row.get(3)?,
                archive_entry: row.get(4)?,
                blake3: row.get(5)?,
                bytes: row.get::<_, i64>(6)? as u64,
                priority: row.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[cfg(test)]
#[path = "profile_priority_tests.rs"]
mod tests;
