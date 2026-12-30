CREATE TABLE game_installations (
    game_id TEXT NOT NULL,
    path TEXT NOT NULL,
    source TEXT NOT NULL,
    PRIMARY KEY (game_id, path)
);
CREATE TABLE managed_packages (
    id TEXT PRIMARY KEY,
    game_path TEXT NOT NULL,
    archive_blake3 TEXT NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE managed_files (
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
CREATE TABLE managed_directories (
    game_path TEXT NOT NULL, root TEXT NOT NULL DEFAULT 'game', path_key TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    identity TEXT,
    PRIMARY KEY(game_path, root, path_key)
);
CREATE TABLE installation_roots (
    game_path TEXT NOT NULL,
    root TEXT NOT NULL,
    path TEXT NOT NULL,
    path_key TEXT NOT NULL UNIQUE,
    PRIMARY KEY(game_path, root)
);
CREATE TABLE pending_directories (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL, root TEXT NOT NULL DEFAULT 'game',
    relative_path TEXT NOT NULL, identity TEXT,
    PRIMARY KEY(transaction_id, ord)
);
CREATE TABLE pending_transactions (
    id TEXT PRIMARY KEY,
    action TEXT NOT NULL,
    status TEXT NOT NULL,
    game_path TEXT NOT NULL,
    package_id TEXT NOT NULL,
    archive_blake3 TEXT
);
CREATE TABLE pending_files (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    relative_path TEXT NOT NULL,
    blake3 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    PRIMARY KEY(transaction_id, ord)
);
CREATE TABLE catalog_provenance (
    package_id TEXT PRIMARY KEY REFERENCES managed_packages(id),
    bucket TEXT NOT NULL,
    game_id TEXT NOT NULL,
    mod_id TEXT NOT NULL
);
CREATE TABLE nexus_provenance (
    package_id TEXT PRIMARY KEY REFERENCES managed_packages(id),
    game_domain TEXT NOT NULL,
    mod_id INTEGER NOT NULL,
    file_id INTEGER NOT NULL,
    file_name TEXT NOT NULL,
    upstream_name TEXT,
    upstream_version TEXT
);
CREATE TABLE package_dependencies (
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    dependency_id TEXT NOT NULL REFERENCES managed_packages(id),
    PRIMARY KEY(package_id, dependency_id)
);
CREATE TABLE pending_created_directories (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    relative_path TEXT NOT NULL,
    identity TEXT,
    base_path TEXT,
    PRIMARY KEY(transaction_id, ord)
);
CREATE TABLE created_directories (
    game_path TEXT NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    path_key TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    identity TEXT,
    PRIMARY KEY(game_path, root, path_key)
);
CREATE TABLE package_conflicts (
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    bucket TEXT NOT NULL,
    game_id TEXT NOT NULL,
    mod_id TEXT NOT NULL,
    archive_blake3 TEXT,
    PRIMARY KEY(package_id, bucket, game_id, mod_id)
);
CREATE TABLE package_requirements (
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    bucket TEXT NOT NULL,
    game_id TEXT NOT NULL,
    mod_id TEXT NOT NULL,
    archive_blake3 TEXT NOT NULL,
    requirement TEXT,
    PRIMARY KEY(package_id, bucket, game_id, mod_id)
);
CREATE TABLE pending_links (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL,
    PRIMARY KEY(transaction_id, ord)
);
CREATE TABLE link_recorded_journals (
    transaction_id TEXT PRIMARY KEY REFERENCES pending_transactions(id)
);
CREATE TABLE pending_stacks (
    id TEXT PRIMARY KEY,
    game_path TEXT NOT NULL
);
CREATE TABLE pending_stack_packages (
    stack_id TEXT NOT NULL REFERENCES pending_stacks(id),
    ord INTEGER NOT NULL,
    package_id TEXT NOT NULL UNIQUE REFERENCES managed_packages(id),
    PRIMARY KEY(stack_id, ord)
);
CREATE TABLE managed_package_releases (
    package_id TEXT PRIMARY KEY REFERENCES managed_packages(id),
    mod_id TEXT NOT NULL,
    version TEXT,
    source TEXT,
    archive_blake3 TEXT,
    catalog TEXT,
    declarations TEXT
);
CREATE TABLE history_operations (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL,
    game_id TEXT NOT NULL,
    installation TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    undoes TEXT
);
CREATE TABLE history_packages (
    operation_id TEXT NOT NULL,
    ord INTEGER NOT NULL,
    mod_id TEXT NOT NULL,
    package_id_before TEXT,
    package_id_after TEXT,
    release_before TEXT,
    release_after TEXT,
    PRIMARY KEY(operation_id, ord)
);
CREATE TABLE history_files (
    operation_id TEXT NOT NULL,
    package_ord INTEGER NOT NULL,
    ord INTEGER NOT NULL,
    root TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    digest_before TEXT,
    digest_after TEXT,
    PRIMARY KEY(operation_id, package_ord, ord)
);
CREATE TABLE generated_files (
    game_path TEXT NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    path_key TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    deploy_id TEXT NOT NULL,
    blake3 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    PRIMARY KEY (game_path, root, path_key)
);
CREATE TABLE pending_deploys (
    transaction_id TEXT PRIMARY KEY REFERENCES pending_transactions(id),
    snapshot TEXT NOT NULL,
    tool TEXT NOT NULL,
    args TEXT NOT NULL,
    outputs TEXT NOT NULL
);
CREATE TABLE profiles (
    id TEXT PRIMARY KEY,
    game_path TEXT NOT NULL,
    name TEXT NOT NULL,
    active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (game_path, name)
);
CREATE UNIQUE INDEX profiles_one_active_per_game
    ON profiles(game_path) WHERE active = 1;
CREATE TABLE profile_packages (
    profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    priority INTEGER NOT NULL CHECK (priority >= 0),
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    PRIMARY KEY (profile_id, package_id),
    UNIQUE (profile_id, priority)
);
CREATE TABLE file_claims (
    package_id TEXT NOT NULL REFERENCES managed_packages(id),
    game_path TEXT NOT NULL,
    root TEXT NOT NULL DEFAULT 'game',
    path_key TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    archive_entry TEXT NOT NULL,
    blake3 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    PRIMARY KEY (package_id, game_path, root, path_key)
);
CREATE INDEX file_claims_by_path
    ON file_claims(game_path, root, path_key);
CREATE TABLE pending_overrides (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL,
    root TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    package_id TEXT NOT NULL,
    blake3 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    PRIMARY KEY (transaction_id, ord)
);
CREATE TABLE pending_restores (
    transaction_id TEXT NOT NULL REFERENCES pending_transactions(id),
    ord INTEGER NOT NULL,
    package_id TEXT NOT NULL,
    archive_entry TEXT NOT NULL,
    blake3 TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    PRIMARY KEY (transaction_id, ord)
);
CREATE TABLE pending_profile_switches (
    transaction_id TEXT PRIMARY KEY REFERENCES pending_transactions(id),
    game_path TEXT NOT NULL,
    from_profile TEXT NOT NULL,
    to_profile TEXT NOT NULL
);
CREATE TABLE history_profile_switches (
    operation_id TEXT PRIMARY KEY,
    game_path TEXT NOT NULL,
    from_profile TEXT NOT NULL,
    to_profile TEXT NOT NULL
);
CREATE TABLE mod_approvals (
                 game_path TEXT NOT NULL,
                 bucket TEXT NOT NULL,
                 mod_id TEXT NOT NULL,
                 native_injector INTEGER NOT NULL DEFAULT 0,
                 executables TEXT NOT NULL DEFAULT '[]',
                 approved_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                 PRIMARY KEY (game_path, bucket, mod_id)
             );

INSERT INTO game_installations VALUES ('test-game','/game','manual');
INSERT INTO installation_roots VALUES ('/game','game','/game','/game'),('/game','content','/game/content','/game/content');
INSERT INTO managed_packages VALUES ('top','/game','aa',1,'2026-12-01 10:00:00'),('below','/game','bb',0,'2026-12-02 10:00:00');
INSERT INTO managed_files VALUES ('/game','game','mods/shared.dll','mods/shared.dll','top','a1',3,'main','shared.dll'),('/game','content','below.dll','below.dll','below','b2',4,'main','below.dll');
INSERT INTO file_claims VALUES ('top','/game','game','mods/shared.dll','mods/shared.dll','shared.dll','a1',3),('below','/game','game','mods/shared.dll','mods/shared.dll','shared.dll','b1',5),('below','/game','content','below.dll','below.dll','below.dll','b2',4);
INSERT INTO managed_directories VALUES ('/game','game','mods/top','mods/top','top','id-1');
INSERT INTO created_directories VALUES ('/game','game','mods','mods','id-2');
INSERT INTO profiles VALUES ('main','/game','default',1,'2026-12-01 10:00:00'),('other','/game','other',0,'2026-12-03 10:00:00');
INSERT INTO profile_packages VALUES ('main','below',0,1),('main','top',1,1),('other','below',0,0);
INSERT INTO mod_approvals VALUES ('/game','main','top',1,'["tool.exe"]','2026-12-01 10:00:00');
INSERT INTO catalog_provenance VALUES ('top','main','test-game','top');
INSERT INTO nexus_provenance VALUES ('below','testdomain',12,34,'below.zip','Below','1.2');
INSERT INTO package_dependencies VALUES ('top','below');
INSERT INTO package_conflicts VALUES ('top','main','test-game','rival','cc');
INSERT INTO package_requirements VALUES ('top','main','test-game','below','bb','>=1');
INSERT INTO managed_package_releases VALUES ('top','top','2.0','https://example.invalid/top.zip','aa','{}','[]');
INSERT INTO generated_files VALUES ('/game','game','out.txt','out.txt','deploy-1','dd',6);
INSERT INTO history_operations VALUES (1,'op-1','install','test-game','/game','2026-12-01T10:00:00Z',NULL),(2,'op-2','undo','test-game','/game','2026-12-02T10:00:00Z','op-1');
INSERT INTO history_packages VALUES ('op-1',0,'top',NULL,'top',NULL,'{}');
INSERT INTO history_files VALUES ('op-1',0,0,'game','mods/shared.dll',NULL,'a1');
INSERT INTO history_profile_switches VALUES ('op-2','/game','other','main');
PRAGMA user_version = 10;
