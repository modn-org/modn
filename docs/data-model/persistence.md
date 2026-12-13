# Persistence mapping

[data-model.md](../data-model.md) describes the entities and boundaries. This
page maps them to the files and SQLite tables that Modn uses today.

The host runs Lua 5.4 through `mlua`. First-party Cyberpunk source is
`games/cyberpunk-2077/` in `modn-org/main`. This repository pins a bucket commit
as the `buckets/main` submodule for its tests. The synthetic module
fixture exercises game-agnostic support.

| Domain concept | Current data |
| --- | --- |
| Game installation | `state.sqlite / game_installations(game_id, path, source)` |
| Managed package | `state.sqlite / managed_packages(id, game_path, archive_blake3, created_at, pinned)` |
| Mod approval | `state.sqlite / mod_approvals(game_path, bucket, mod_id, native_injector, executables)` |
| Catalog provenance | `state.sqlite / catalog_provenance(package_id, bucket, game_id, mod_id)` |
| Nexus provenance | `state.sqlite / nexus_provenance(package_id, game_domain, mod_id, file_id, file_name, upstream_name, upstream_version)` |
| Dependency links | `state.sqlite / package_dependencies(package_id, dependency_id)` |
| Installation root | `state.sqlite / installation_roots(game_path, root, path, path_key)` |
| Profile | `state.sqlite / profiles(id, game_path, name, active, created_at)` |
| Profile membership | `state.sqlite / profile_packages(profile_id, package_id, priority, enabled)` |
| File claim | `state.sqlite / file_claims(package_id, game_path, root, path_key, relative_path, archive_entry, blake3, bytes)` |
| File ownership (winner) | `state.sqlite / managed_files(game_path, root, path_key, relative_path, package_id, blake3, bytes, profile_id, archive_entry)` |
| Directory ownership | `state.sqlite / managed_directories(game_path, root, path_key, ...)` |
| Created folder | `state.sqlite / created_directories(game_path, root, path_key, ...)` |
| Pending transaction | `state.sqlite / pending_transactions(id, action, status, game_path, package_id, archive_blake3), pending_files(transaction_id, ord, root, relative_path, blake3, bytes), pending_directories, pending_overrides, pending_restores, pending_profile_switches` |
| Generated file | `state.sqlite / generated_files(game_path, root, path_key, relative_path, deploy_id, blake3, bytes)` |
| Pending deploy | `state.sqlite / pending_deploys(transaction_id, snapshot, tool, args, outputs)` |
| Deploy snapshot | `<state_root>/deploy-<id>/` with `manifest.json` and `objects/<ordinal>` |
| Package conflict evidence | `state.sqlite / package_conflicts(package_id, bucket, game_id, mod_id, archive_blake3)` |
| Package requirement evidence | `state.sqlite / package_requirements(package_id, bucket, game_id, mod_id, archive_blake3, requirement)` |
| Package release metadata | `state.sqlite / managed_package_releases(package_id, mod_id, version, source, archive_blake3, catalog, declarations)` |
| Operation history | `state.sqlite / history_operations, history_packages, history_files, history_profile_switches` |
| Official game module | `main/games/<game-id>/module.json` and `module.lua` in the local bucket copy |
| Retained module release | `<data-directory>/game-modules/<game-id>/versions/<version>/`, with a verified `registration.json` receipt |
| Active or pinned module release | `<data-directory>/game-modules/<game-id>/current` and `pin.json` |
| Bucket module trust | `buckets/registrations/<name>.json / module_trust.signer_key_id` |
| Development override | In-memory per-invocation `--module-src` / `--src` |
| Bucket packages | Local `main` copy, registered local directories and explicitly synced Git and ZIP catalog snapshots |

The manager schema stores each pin as `pinned INTEGER NOT NULL DEFAULT 0`.
A fresh package starts unpinned.
A pin belongs to one managed package and disappears when that package is uninstalled.
Pin changes hold the manager transaction lock and change no ownership or game files.

A Nexus provenance row belongs to one managed package that came from an
`nxm://` link.
It records the game domain, mod ID, file ID and file name.
It also records the upstream name and version when the caller knows them.
It never records an API key, an nxm grant value or a download URL.
The row commits in the same transaction as the package.
Uninstall and rollback remove it with the package.
Undoing an uninstall restores it with the package.

## Installation roots

Manager state records the roots of each installation.
The root model uses the `game` root and, for a module that declares `content_root`, the `content` root.
Pending journal rows record the root label.
An installation is identified by its canonical `game_path`.
A root is identified by its label within that installation and by its canonical `path`.
The labels are `game` and, for a module that declares `content_root`, `content`.
The game root's path is the installation path.
The content root is resolved from the declared appdata base and recorded when an installation first writes content there.

- Every owned file, owned directory and created folder names its root.
  Its ownership key is `(game_path, root, path_key)`.
- `path_key` in `installation_roots` is the ownership key of the canonical root path.
  It is unique, so two installations cannot record one canonical root.
  On Windows the key folds case, so case spellings of one folder collide.
- Modn records the game root when it registers a game and when an install commits ownership.
  It records a content root before staging files below it.
- Pending journal rows name the root of each file, directory and created folder.
  A created folder may instead name an appdata base, so recovery removes only folders the interrupted transaction created.
- Transactions and recovery resolve the root through its record.
  If the recorded path is missing, is a link or junction,
  or now canonicalizes to a different path, the operation refuses and writes nothing.
- An installation without a recorded root has committed no ownership.
  It resolves its game root as before, from the canonical game path.

## State schema

A writable open creates the current schema in one transaction.
An existing state database from an earlier schema version is refused at read-write and read-only open, and Modn does not change its contents.
There are no legacy views and no migration path.

The current manager schema is version 10. It adds the `nexus_provenance`
table to the version 9 schema, which added the `generated_files` and
`pending_deploys` tables to version 8. Version 8 added the profile
tables, the `managed_files` columns and `history_profile_switches`. Operation
history and the package release metadata are in version 9.
A package without recorded release metadata has no version or source in its
uninstall history; the history names only the archive BLAKE3 pin. See
[history.md](../history.md).

This build refuses a state database written by an earlier schema version.
The message names the file, the found and required versions, and says that Modn
did not read or change the database. If a transaction is pending in that
database, run `modn recover` with the earlier build first. Then move the file
aside to start a new state; the files Modn installed stay on disk but are no
longer tracked. See
[transactions.md](../transactions.md#state-schema-10).

## Approvals

The `mod_approvals` table is keyed by `(game_path, bucket, mod_id)` and stores a
native-injector flag and a JSON array of normalized executable payload paths.
A writable open creates it in the same transaction as the rest of the schema.
State from an earlier schema version is refused before this table is read.
Approvals are independent of ownership, managed packages and pending
transactions; uninstall and recovery do not change them.

## Bucket package layout

The bucket contract v2 validates current releases at
`mods/<game-id>/<mod-id>.json` and other releases at
`mods/<game-id>/<mod-id>@<version>.json`. `main` and trusted signed Git
catalogs may publish game modules at `games/<game-id>/module.json` and
`module.lua`. A mod update is a pending uninstall journal and a pending
install journal; one commit retires the old managed package and moves its
dependency links to the new one. Explicit Git-backed community catalog sync is available; see [sources.md](../sources.md).
