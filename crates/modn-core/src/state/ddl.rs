use super::profiles;
use anyhow::Result;
use rusqlite::Connection;

pub(super) fn create(connection: &Connection) -> Result<()> {
    connection.execute_batch(DDL)?;
    connection.execute_batch(profiles::DDL)?;
    connection.execute_batch(PROVIDER_PROVENANCE)?;
    connection.execute_batch(SETTINGS_FOLDERS)?;
    Ok(())
}

pub(super) const PROVIDER_PROVENANCE: &str = "\
CREATE TABLE IF NOT EXISTS provider_provenance (
    package_id TEXT PRIMARY KEY REFERENCES managed_packages(id),
    provider TEXT NOT NULL,
    package TEXT NOT NULL,
    version TEXT NOT NULL
);
";

pub(super) const SETTINGS_FOLDERS: &str = "\
CREATE TABLE IF NOT EXISTS settings_folders (
    game_path TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    PRIMARY KEY(game_path, relative_path)
);
";

const DDL: &str = "\
CREATE TABLE IF NOT EXISTS game_installations (
    game_id TEXT NOT NULL,
    path TEXT NOT NULL,
    source TEXT NOT NULL,
    PRIMARY KEY (game_id, path)
);
CREATE TABLE IF NOT EXISTS managed_packages (
    id TEXT PRIMARY KEY,
    game_path TEXT NOT NULL,
    archive_blake3 TEXT NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS managed_files (
    game_path TEXT NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    path_key TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    blake3 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    profile_id TEXT NOT NULL DEFAULT '',
    archive_entry TEXT NOT NULL DEFAULT '',
    PRIMARY KEY(game_path, root, path_key)
);
CREATE TABLE IF NOT EXISTS managed_directories (
    game_path TEXT NOT NULL, root TEXT NOT NULL DEFAULT 'game', path_key TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    identity TEXT,
    PRIMARY KEY(game_path, root, path_key)
);
CREATE TABLE IF NOT EXISTS installation_roots (
    game_path TEXT NOT NULL,
    root TEXT NOT NULL,
    path TEXT NOT NULL,
    path_key TEXT NOT NULL UNIQUE,
    PRIMARY KEY(game_path, root)
);
CREATE TABLE IF NOT EXISTS pending_directories (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL, root TEXT NOT NULL DEFAULT 'game',
    relative_path TEXT NOT NULL, identity TEXT,
    PRIMARY KEY(transaction_id, ord)
);
CREATE TABLE IF NOT EXISTS pending_transactions (
    id TEXT PRIMARY KEY,
    action TEXT NOT NULL,
    status TEXT NOT NULL,
    game_path TEXT NOT NULL,
    package_id TEXT NOT NULL,
    archive_blake3 TEXT
);
CREATE TABLE IF NOT EXISTS pending_files (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    relative_path TEXT NOT NULL,
    blake3 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    PRIMARY KEY(transaction_id, ord)
);
CREATE TABLE IF NOT EXISTS catalog_provenance (
    package_id TEXT PRIMARY KEY REFERENCES managed_packages(id),
    bucket TEXT NOT NULL,
    game_id TEXT NOT NULL,
    mod_id TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS nexus_provenance (
    package_id TEXT PRIMARY KEY REFERENCES managed_packages(id),
    game_domain TEXT NOT NULL,
    mod_id INTEGER NOT NULL,
    file_id INTEGER NOT NULL,
    file_name TEXT NOT NULL,
    upstream_name TEXT,
    upstream_version TEXT
);
CREATE TABLE IF NOT EXISTS package_dependencies (
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    dependency_id TEXT NOT NULL REFERENCES managed_packages(id),
    PRIMARY KEY(package_id, dependency_id)
);
CREATE TABLE IF NOT EXISTS pending_created_directories (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    relative_path TEXT NOT NULL,
    identity TEXT,
    base_path TEXT,
    PRIMARY KEY(transaction_id, ord)
);
CREATE TABLE IF NOT EXISTS created_directories (
    game_path TEXT NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    path_key TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    identity TEXT,
    PRIMARY KEY(game_path, root, path_key)
);
CREATE TABLE IF NOT EXISTS package_conflicts (
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    bucket TEXT NOT NULL,
    game_id TEXT NOT NULL,
    mod_id TEXT NOT NULL,
    archive_blake3 TEXT,
    PRIMARY KEY(package_id, bucket, game_id, mod_id)
);
CREATE TABLE IF NOT EXISTS package_requirements (
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    bucket TEXT NOT NULL,
    game_id TEXT NOT NULL,
    mod_id TEXT NOT NULL,
    archive_blake3 TEXT NOT NULL,
    requirement TEXT,
    PRIMARY KEY(package_id, bucket, game_id, mod_id)
);
CREATE TABLE IF NOT EXISTS pending_links (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL,
    PRIMARY KEY(transaction_id, ord)
);
CREATE TABLE IF NOT EXISTS link_recorded_journals (
    transaction_id TEXT PRIMARY KEY REFERENCES pending_transactions(id)
);
CREATE TABLE IF NOT EXISTS pending_stacks (
    id TEXT PRIMARY KEY,
    game_path TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS pending_stack_packages (
    stack_id TEXT NOT NULL REFERENCES pending_stacks(id),
    ord INTEGER NOT NULL,
    package_id TEXT NOT NULL UNIQUE REFERENCES managed_packages(id),
    PRIMARY KEY(stack_id, ord)
);
CREATE TABLE IF NOT EXISTS managed_package_releases (
    package_id TEXT PRIMARY KEY REFERENCES managed_packages(id),
    mod_id TEXT NOT NULL,
    version TEXT,
    source TEXT,
    archive_blake3 TEXT,
    catalog TEXT,
    declarations TEXT
);
CREATE TABLE IF NOT EXISTS history_operations (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL,
    game_id TEXT NOT NULL,
    installation TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    undoes TEXT
);
CREATE TABLE IF NOT EXISTS history_packages (
    operation_id TEXT NOT NULL,
    ord INTEGER NOT NULL,
    mod_id TEXT NOT NULL,
    package_id_before TEXT,
    package_id_after TEXT,
    release_before TEXT,
    release_after TEXT,
    PRIMARY KEY(operation_id, ord)
);
CREATE TABLE IF NOT EXISTS history_files (
    operation_id TEXT NOT NULL,
    package_ord INTEGER NOT NULL,
    ord INTEGER NOT NULL,
    root TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    digest_before TEXT,
    digest_after TEXT,
    PRIMARY KEY(operation_id, package_ord, ord)
);
CREATE TABLE IF NOT EXISTS generated_files (
    game_path TEXT NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    path_key TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    deploy_id TEXT NOT NULL,
    blake3 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    PRIMARY KEY (game_path, root, path_key)
);
CREATE TABLE IF NOT EXISTS pending_deploys (
    transaction_id TEXT PRIMARY KEY REFERENCES pending_transactions(id),
    snapshot TEXT NOT NULL,
    tool TEXT NOT NULL,
    args TEXT NOT NULL,
    outputs TEXT NOT NULL
);
";
