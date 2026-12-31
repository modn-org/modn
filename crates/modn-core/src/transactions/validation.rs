use super::claim::{ClaimedPath, PlanOverride};
use super::journal::Roots;
use super::standing::{path_key, Standing};
use crate::archive::{validated_name, Inspection};
use crate::error::{coded, ErrorCode};
use crate::planning::case_collision::{self, Spellings};
use crate::planning::disk_names::DiskNames;
use crate::planning::{
    approved_tool_executable, existing_destination_issue, insert_destination,
    prohibited_archive_entry, prohibited_payload, InstallPlan,
};
use crate::state::{is_recorded, resolve_root, RootKind, Store};
use anyhow::{bail, Context, Result};
use rusqlite::params;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 4 * 1024 * 1024 * 1024;
const MAX_TOTAL: u64 = 8 * 1024 * 1024 * 1024;

pub(crate) fn validate_transaction_root(game: &Path) -> Result<PathBuf> {
    let metadata = fs::symlink_metadata(game)?;
    if !metadata.file_type().is_dir() || metadata.file_type().is_symlink() {
        bail!("transaction root must be a real directory, not a link");
    }
    Ok(game.canonicalize()?)
}

impl Store {
    pub(crate) fn transaction_root(&self, game: &Path) -> Result<PathBuf> {
        let installation = validate_transaction_root(game)?;
        if installation != game && is_recorded(&self.connection, game)? {
            resolve_root(&self.connection, game, RootKind::Game)?;
        }
        resolve_root(&self.connection, &installation, RootKind::Game)
    }
}

pub(super) fn validate_execution_plan(
    inspection: &Inspection,
    roots: &Roots,
    proposal: &InstallPlan,
    approved: &[String],
    managed: &BTreeSet<String>,
) -> Result<()> {
    validate_plan(
        inspection,
        roots,
        proposal,
        approved,
        ExistingTargets::Refuse,
        managed,
    )
}

#[derive(Clone, Copy)]
pub(super) enum ExistingTargets {
    Refuse,
    Adopt,
}

pub(super) fn validate_plan(
    inspection: &Inspection,
    roots: &Roots,
    proposal: &InstallPlan,
    approved: &[String],
    existing: ExistingTargets,
    managed: &BTreeSet<String>,
) -> Result<()> {
    if !inspection.format.is_installable() {
        bail!("transaction executor supports only ZIP and 7z operations");
    }
    if proposal.status != crate::planning::PlanStatus::Reviewable
        || !proposal.blockers.is_empty()
        || !proposal.metadata_only
    {
        return Err(coded(
            ErrorCode::PlanBlocked,
            format!(
                "blocked or invalid installation proposal cannot be executed{}",
                proposal.blocker_details()
            ),
        ));
    }
    if proposal.archive_blake3 != inspection.blake3 {
        bail!("archive changed since the proposed installation was reviewed");
    }
    if validate_transaction_root(&proposal.game_installation)? != roots.game {
        bail!("installation proposal targets a different game root");
    }
    if proposal.operations.is_empty() && proposal.kept_settings.is_empty() {
        bail!("installation proposal contains no file operations");
    }

    let approved_sources: HashSet<_> = proposal
        .operations
        .iter()
        .filter(|operation| {
            approved_tool_executable(&operation.source, &operation.destination, approved)
        })
        .map(|operation| operation.source.as_str())
        .collect();
    let mut sources = HashMap::new();
    for entry in &inspection.files {
        if prohibited_archive_entry(&entry.entry)
            && !approved_sources.contains(entry.entry.as_str())
        {
            bail!("executable payload is not supported: {}", entry.entry);
        }
        sources.insert(entry.entry.as_str(), entry.bytes);
    }
    let mut selected = HashSet::new();
    let mut targets = BTreeSet::new();
    let mut spellings = Spellings::default();
    let mut disk = DiskNames::default();
    let mut total = 0u64;
    for operation in &proposal.operations {
        if operation.source.len() > 4_096 || !selected.insert(operation.source.as_str()) {
            bail!("invalid or duplicate source: {}", operation.source);
        }
        let Some(&actual_bytes) = sources.get(operation.source.as_str()) else {
            bail!("source is not present in ZIP: {}", operation.source);
        };
        if operation.bytes != actual_bytes || operation.bytes > MAX_FILE {
            bail!(
                "source size mismatch or file exceeds 4 GiB: {}",
                operation.source
            );
        }
        total = total
            .checked_add(operation.bytes)
            .ok_or_else(|| anyhow::anyhow!("total operation size overflow"))?;
        if total > MAX_TOTAL {
            bail!("total installation exceeds 8 GiB");
        }
        if operation.destination.len() > 1_024
            || !validated_name(&operation.destination)
                .is_ok_and(|name| name == operation.destination)
            || ((prohibited_payload(&operation.source)
                || prohibited_payload(&operation.destination))
                && !approved_tool_executable(&operation.source, &operation.destination, approved))
        {
            bail!("invalid destination: {}", operation.destination);
        }
        if operation.kind.is_empty()
            || operation.kind.len() > 64
            || !operation
                .kind
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            bail!("invalid operation kind: {}", operation.kind);
        }
        let root = RootKind::from_label(&operation.root)
            .with_context(|| format!("unknown operation root: {}", operation.root))?;
        if operation.owned_directory.is_some() && root != RootKind::Game {
            bail!("exclusive directories are not supported under the content root");
        }
        let root_path = roots.path(root)?;
        if let Some(code) = insert_destination(
            &mut targets,
            operation.root.as_str(),
            &operation.destination,
        ) {
            bail!("{code}: {}", operation.destination);
        }
        if case_collision::HOST_KEEPS_BOTH_SPELLINGS {
            if spellings.conflicts(&operation.root, &operation.destination) {
                bail!(
                    "{}: {}",
                    case_collision::CODE,
                    case_collision::message(&operation.destination)
                );
            }
            spellings.insert(&operation.root, &operation.destination);
        }
        let managed_file = managed.contains(&path_key(&operation.root, &operation.destination));
        if let Some(code) =
            existing_destination_issue(root_path, &operation.destination, managed_file).filter(
                |code| *code != "EXISTING_FILE" || matches!(existing, ExistingTargets::Refuse),
            )
        {
            bail!("{code}: {}", operation.destination);
        }
        if let Some(found) = disk.second_name(root_path, &operation.destination) {
            bail!(
                "{}: {}",
                case_collision::CODE,
                case_collision::same_name_message(&operation.destination, &found)
            );
        }
    }
    Ok(())
}

impl Store {
    pub(crate) fn claim_overrides(
        &self,
        game: &Path,
        plan: &InstallPlan,
        replaced: Option<&str>,
    ) -> Result<Vec<PlanOverride>> {
        let mut overrides = Vec::new();
        for root in [RootKind::Game, RootKind::Content] {
            let paths = plan
                .operations
                .iter()
                .filter(|operation| operation.root == root.label())
                .map(|operation| ClaimedPath {
                    destination: &operation.destination,
                    archive_entry: &operation.source,
                    bytes: operation.bytes,
                });
            overrides.extend(validate_ownership_paths(self, game, root, paths, replaced)?);
        }
        if let Some(replaced) = replaced {
            let standing = Standing::of(self, game, replaced)?;
            overrides.retain(|entry| standing.writes(&entry.root, &entry.destination));
        }
        Ok(overrides)
    }

    pub(crate) fn claimed_spellings(
        &self,
        game: &Path,
        replaced: Option<&str>,
    ) -> Result<Spellings> {
        let mut claimed = Spellings::default();
        if case_collision::HOST_KEEPS_BOTH_SPELLINGS {
            for root in [RootKind::Game, RootKind::Content] {
                for table in ["file_claims", "managed_directories"] {
                    for path in owned_paths(self, game, root, "relative_path", table, replaced)? {
                        claimed.insert(root.label(), &path);
                    }
                }
            }
        }
        Ok(claimed)
    }
}

pub(super) fn validate_ownership(
    store: &Store,
    game: &Path,
    proposal: &InstallPlan,
    replaced: Option<&str>,
) -> Result<Vec<PlanOverride>> {
    let claimed = store.claimed_spellings(game, replaced)?;
    for operation in &proposal.operations {
        if claimed.conflicts(&operation.root, &operation.destination) {
            bail!(
                "{}: {}",
                case_collision::CODE,
                case_collision::message(&operation.destination)
            );
        }
    }
    store.claim_overrides(game, proposal, replaced)
}

fn validate_ownership_paths<'a>(
    store: &Store,
    game: &Path,
    root: RootKind,
    paths: impl IntoIterator<Item = ClaimedPath<'a>>,
    replaced: Option<&str>,
) -> Result<Vec<PlanOverride>> {
    let selected = PathBuf::from(super::ownership_key(&game.to_string_lossy()));
    let mut roots = store
        .connection
        .prepare("SELECT DISTINCT game_path FROM managed_packages")?;
    let roots = roots
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for recorded in roots {
        let other = PathBuf::from(super::ownership_key(&recorded));
        if other != selected && (other.starts_with(&selected) || selected.starts_with(&other)) {
            bail!("installation root overlaps another managed installation");
        }
    }
    let reservations = store.file_reservations(game, root, replaced)?;
    let directories = owned_paths(
        store,
        game,
        root,
        "relative_path",
        "managed_directories",
        replaced,
    )?;
    let mut targets = BTreeSet::new();
    let mut overrides = Vec::new();
    for path in paths {
        let destination = path.destination;
        let folded = super::directory::case_key(destination);
        if directories.iter().any(|root| {
            let key = super::directory::case_key(root);
            folded == key || folded.starts_with(&format!("{key}/"))
        }) {
            bail!("destination is inside an exclusively owned directory: {destination}");
        }
        if let Some(code) = insert_destination(&mut targets, root.label(), destination) {
            bail!("{code}: {destination}");
        }
        let Some(reservation) = reservations.get(&super::ownership_key(destination)) else {
            continue;
        };
        if !store.claims_in_active_profile(game, &reservation.package_id)? {
            bail!("CONFLICT: claim owner is not in the active profile: {destination}");
        }
        overrides.push(PlanOverride {
            root: root.label().to_owned(),
            destination: destination.to_owned(),
            package_id: None,
            blake3: None,
            bytes: path.bytes,
            archive_entry: path.archive_entry.to_owned(),
            replaced_package: reservation.package_id.clone(),
            replaced_blake3: reservation.blake3.clone(),
        });
    }
    Ok(overrides)
}

pub(super) fn owned_paths(
    store: &Store,
    game: &Path,
    root: RootKind,
    column: &str,
    table: &str,
    replaced: Option<&str>,
) -> Result<Vec<String>> {
    let mut query = store.connection.prepare(&format!(
        "SELECT {column} FROM {table} WHERE game_path=?1 AND root=?2 AND package_id IS NOT ?3"
    ))?;
    let paths = query
        .query_map(
            params![game.to_string_lossy().as_ref(), root.label(), replaced],
            |row| row.get::<_, String>(0),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(paths)
}

pub(super) fn validate_directory_reservations(
    store: &Store,
    game: &Path,
    directories: &[String],
    replaced: Option<&str>,
) -> Result<()> {
    let occupied = owned_paths(
        store,
        game,
        RootKind::Game,
        "relative_path",
        "managed_files",
        replaced,
    )?;
    let owned_dirs = owned_paths(
        store,
        game,
        RootKind::Game,
        "relative_path",
        "managed_directories",
        replaced,
    )?;
    for directory in directories {
        let key = super::directory::case_key(directory);
        if occupied.iter().chain(owned_dirs.iter()).any(|owned| {
            let owned = super::directory::case_key(owned);
            owned == key
                || owned.starts_with(&format!("{key}/"))
                || key.starts_with(&format!("{owned}/"))
        }) {
            bail!("exclusive directory overlaps existing ownership: {directory}");
        }
    }
    Ok(())
}
