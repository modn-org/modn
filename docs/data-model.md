# Modn data model

This document describes the **target** bucket-first domain model and maps it to
Modn's existing implementation. It is a design contract, not a database
migration or a claim that the target is shipped. See [glossary.md](glossary.md)
for preferred terms and [vision.md](vision.md) for product direction and
where planned work is tracked.

## Domain boundaries

Modn separates **first-party executable game support**, **catalog metadata**,
and **managed installation state**.

First-party Lua 5.4 modules live at `games/<game-id>/` of the `modn-org/main`
bucket repository as `module.json` and `module.lua`. Each `module.json`
declares the host API version that it needs. Modn embeds no bucket manifests or modules.
The development-only `--module-src` flag selects a local source for one command;
it does not change any persistent selection or stored installation record.

Buckets contain mod-package manifests and source metadata. The official `main`
bucket and the signed Git catalogs the user trusts for modules may contain game
modules. Modn ignores modules from other buckets, and local folder buckets
cannot be module sources. Trusted third-party modules are imported into a
versioned registry after explicit approval. A bucket
record is not evidence of installed content; an archive hash proves exact
bytes, not harmlessness. Catalog updates cannot modify game files.
Rust owns managed transactions, file and directory ownership, rollback,
recovery and path validation; Lua supplies game-specific policy and proposals.

## Relationships

```text
FirstPartyGameModule -> Game -> GameInstallation
Bucket -> BucketSnapshot -> ModRelease -> Game
                                     -> ArtifactSource
                                     -> Dependency -> ModRelease
GameInstallation -> ManagedPackage -> OwnershipClaim
                 -> Profile -> ProfileMembership -> ManagedPackage
                 -> FileClaim
                 -> PendingTransaction
                 -> PendingDeploy -> DeploySnapshot
                 -> ModApproval
                 -> GeneratedFile
```

A game can have multiple installations, each with independent ownership and
transaction state. Mod IDs are qualified by bucket and game when ambiguous.

## Bucket catalog entities (target)

### Bucket

| Field | Meaning |
| --- | --- |
| `bucket_id` | Registered catalog name, for example `main`. |
| `source` | Verified local `main` copy, registered local directory, explicitly synchronized Git catalog or explicitly synchronized ZIP catalog. |
| `revision` | Selected catalog snapshot/revision. |
| `title` | Human-readable catalog name. |
| `module_trust` | Stored signer key ID that accepts this bucket's module code. A trusted signed Git or ZIP catalog has this record; other buckets do not. |

The install script runs `modn bucket update` to fetch the official `main` bucket.
Modn never fetches it implicitly. A missing copy prompts the user to run that command.
The update verifies a minisign signature over the catalog digest with the signer
key built into Modn. It refuses an unsigned or invalid release and keeps the
installed copy.
The update fetches the newest supported `modn-org/main`
release, and it refuses a bucket with a module this Modn cannot run.
The local copy works offline and changes only on explicit update. `main` and the
signed Git and ZIP catalogs the user trusts for modules may contain game modules.
Modn ignores modules from other buckets, and local folder buckets cannot be
module sources. Registering a bucket never authorizes modification of a game installation.

A distributed catalog registration records its source kind (`git` or `zip`) and
source, the ordered mirror list from the latest verified revision, and the
pinned signer key ID and public key. It also records the pinned revocation key ID
and public key when the first sync named one. A rotation moves the pin to the
successor and records the old key ID in `previous_signers`; a revocation records
the old key ID in `revoked_signers`. The registration also keeps the BLAKE3
digest of an applied rotation or revocation statement, so a repeated statement
changes no key.
A trusted catalog's `module_trust` record names its signer key ID. A signed
rotation moves that record to the successor key, and a revocation clears it.

### Game and game installation

**Game** has a stable `game_id` such as `cyberpunk-2077`.
A **GameInstallation** has `game_id`, canonical `path`, and registration
or discovery `source`. Its validation and layout are supplied by Modn's
first-party Lua policy. Do not confuse an identity with a physical installation.

### First-party game module

Each supported game has one `module.json` and `module.lua` in `main`.
The manifest declares `game_id`, `version`, `api_version` and
`entrypoint`. Explicit bucket updates can change supported game policies.
A caller can explicitly provide a temporary alternative source for tests;
a missing or mismatched override fails without falling back.

### Game module release

A **GameModuleRelease** is one version of a trusted third-party module. Its
identity is the required `version` plus the BLAKE3 digest of `module.json` and
its entrypoint. The registry keeps every retained release and one active release:

```text
<data>/game-modules/<game-id>/
  current                      # active version string
  pin.json                     # optional pin: version and digest
  versions/<version>/
    module.json
    module.lua
    registration.json          # identity, digest and source receipt
```

`current` and `pin.json` are manager metadata. Pin and rollback change only
these pointers, so they affect future plans and never installed files. Import
stages a release in private storage and switches `current` atomically. A failed
import keeps the previous release. A retained version with a different digest is
refused. An unversioned entry from an earlier release is refused and must be
registered again.

### Mod release (package manifest)

| Field | Meaning |
| --- | --- |
| `bucket_id`, `revision` | Originating catalog snapshot. |
| `game_id`, `mod_id` | Game and logical mod identity. |
| `version` | Exact mod release version. |
| `name` | User-facing name. |
| `archive_format` | ZIP or 7z, where supported. |
| `blake3` | BLAKE3 pin of the original distribution archive. A release digest is typed: a catalog pin, a digest Modn computed after a fetch, or unknown (a Git release before Modn fetches it). |
| `sources` | Ordered artifact sources: HTTPS URLs, pinned GitHub release assets, pinned Nexus Mods files, Git commits or manual archives. Modn tries them in order and uses the first whose bytes match the archive pin; a `manual` source is never started automatically. See [sources.md](sources.md#artifact-source-fallback). |
| `redistributable` | True when the author allows redistribution of the archive; defaults to false. |
| `upstream_sha256` | Original upstream SHA-256, when known. Provenance only; Modn never verifies it. |
| `dependencies` | Documented required/optional/conflicting relations. |
| `native_injector` | True when the release loads native code into the game process; the caller must opt in. |
| `summary`, `description` | Optional one-line summary and plain-text description for a catalog browser. |
| `authors`, `tags` | Optional author names and lowercase tag ids for a catalog browser. |
| `media` | Optional pinned images: an HTTPS `url`, a BLAKE3 pin and a `size`. At most 8 MiB per file and 32 MiB per release. |
| `compatibility` | Verified known game/framework requirements, if any. |

Contract v2 records live at `mods/<game-id>/<mod-id>.json` and
`mods/<game-id>/<mod-id>@<version>.json`. `games/<game-id>/` holds only
first-party game modules.

An eventual fully qualified identity may be
`<bucket>/<game>/<mod>@<version>`. **This is a proposed identity**, not a
stable CLI contract. Within one bucket, logical IDs must not collide
silently. The current resolver checks cycles, missing references, ambiguous names and supported version requirements.

### Artifact source and verified artifact

An **ArtifactSource** describes an HTTPS URL, a pinned GitHub release asset, a
pinned Nexus Mods file, a Git commit or a manual archive source. A Git release
has no archive digest until Modn fetches and hashes it; until then its release
digest is the unknown case, not a digest value. GitHub
selectors contain repository, tag and asset names. A Nexus selector contains
the game domain, mod ID, file ID and file name. Approved acquisition validates
bounded provider metadata before verified retrieval. A Nexus download sends the
API key only to `api.nexusmods.com` and, for a free account, carries the nxm
link grant. The key and grant never enter a cache name, state record or journal.
Ordinary dry runs remain offline and read-only. A **VerifiedArtifact** is a cache entry whose bytes match the pinned
archive hash. Neither is an ownership record for a game installation.

Verified cache reuse can return an existing payload for another package or source alias with the same pinned digest.
Every reuse verifies bytes. It creates no alias file and never deduplicates mutable game files.
A checksum match alone is not a publisher authenticity guarantee.

## Theme entities

Theme data lives in the Modn data directory under `themes/`: `registry/` holds
registered theme copies, `selection/` holds selection records, and `themes.lock`
is the lock file. Themes never take part in install ownership or rollback.

### Theme

A **Theme** is a validated set of CSS files and assets that changes how the
Modn desktop looks for one game. It lives in a bucket at
`themes/<game-id>/<theme-id>/` and holds `theme.json`, `theme.css`, optional
variant stylesheets and `assets/`. Rust validates it, because a theme is
low-trust content. It cannot run code, load remote resources or change a
destructive confirmation. A theme never owns a game file.

### Theme variant

A **Theme variant** is one optional `theme.<variant>.css` stylesheet that the
theme lists in `theme.json`. It applies after `theme.css`.

### Theme registration

A **Theme registration** is Modn's copy of a local theme. `modn theme register
<directory>` validates the directory, copies it under `themes/registry/` and
records the id, game, BLAKE3 digest, source label and registered-at time. Every
load checks the digest and skips a mismatch with `digest-mismatch`. Registration
needs no trust step, because a theme cannot run code.

### Theme selection

A **Theme selection** is the Modn state record of one game's theme id and
optional theme variant. Modn owns it; the desktop reads it and never stores the
choice. For a game, resolve uses the selected theme first, then the official
theme from `main`, then the default theme (none).

## Installation and ownership entities

### Installation plan

A transient proposal containing the chosen game installation, first-party module,
exact bucket snapshot and releases, verified archive digests, dependencies,
destination operations, conflicts and explicit approvals required.

Preview is not installation. A trusted Lua module can propose operations, but
Rust must validate and stage managed writes before recording ownership.

### Managed package

A committed installation record for a specific game installation, linked to
an original archive digest and its ownership claims. Catalog installations
also record their originating `bucket/game/mod` and the managed packages that
satisfied their dependencies, committed atomically with ownership. Recorded
dependencies cannot be uninstalled while a dependent remains. Provenance does
not replace the ownership evidence.

### Profile, membership and file claim

A **Profile** is a named set of managed packages for one game installation. Its
memberships have a priority and an enabled flag. Exactly one profile is active,
and the active profile decides the files on disk. A package may belong to
several profiles, so a claim and its archive bytes serve every profile.

Three tables hold the profile, membership and claim state:

- `profiles(id, game_path, name, active, created_at)` holds the name, the
  active flag and one row per installation and name. A partial unique index
  allows at most one active profile per installation.
- `profile_packages(profile_id, package_id, priority, enabled)` holds one
  membership. A higher priority wins a shared path, and rank 1 is the winner.
  A disabled membership keeps its priority but is ignored.
- `file_claims(package_id, game_path, root, path_key, relative_path,
  archive_entry, blake3, bytes)` holds every path that a package claims, whether
  it wins or loses. The table has no winner column.

`managed_files` stays the on-disk winner table. Its rows name the active
profile in `profile_id` and the archive member in `archive_entry`. The winner of
a path is the enabled claimant with the highest priority in the active profile.
A package that loses a path keeps a **shadowed claim** in `file_claims`.

An install joins the active profile at the next priority. Its bytes replace the
current winner of any shared path, and the previous owner keeps its claim. An
uninstall of a winner writes the next claimant's verified bytes from the
archive cache. A profile switch changes the active flag, the `managed_files`
rows and the bytes on disk. One SQLite transaction also writes its history
record. The switch never changes `file_claims`, package rows or release
metadata.

Deleting an inactive profile removes its memberships and every package that no
other profile contains. The active profile and the only profile are refused.
There is no migration: state schema 8 added these tables and the `managed_files`
columns, state schema 9 adds the deploy tables, and state schema 10 adds
`nexus_provenance`; an earlier schema is refused before it is read.

### Mod approval

A **ModApproval** records the capabilities of one catalog mod that the user
approved for one game installation. Its identity is
`(game_path, bucket, mod_id)`: two buckets may publish a mod with the same ID,
and an approval for one publisher must not cover the other.

- `native_injector` records that native code is approved.
- `executables` is the set of normalized game-relative executable payload
  paths that are approved.

An install or update whose release capabilities the approval covers needs no
flag. A release that adds native code or an executable path is refused with
`NATIVE_INJECTOR_NOT_ALLOWED` or `APPROVAL_REQUIRED` until the user passes the
matching flag or confirms the executable paths interactively. A committed
operation then stores or widens the approval. A cancelled, refused, dry-run or
rolled-back operation stores nothing. Uninstall keeps the approval. A release
that drops a capability does not shrink it. An undo restore reads the stored
approval and the explicit flags but writes no approval. An explicit
`--allow-executable` path for an undeclared archive member authorizes that
operation and is not stored. Only the CLI backend writes approvals; the MCP and
desktop surfaces inherit the stored decision. There is no approval revoke
command.

### Ownership claim

A recorded file or exclusive directory target owned by one managed package
in one game installation.

- In a newly created per-mod directory, the claim covers the directory and
  its runtime-generated contents; cleanup checks directory identity.
- In a shared game location, Modn claims **individual files**, including
  their paths, size and digest.
- Two managed packages may claim one path. Profile priority decides the winner,
  and the losing package keeps a shadowed claim.
- Pre-existing files and directories are not silently adopted or overwritten.
  Unmanaged content stays outside managed uninstall authority.

### Pending transaction and recovery

An incomplete install or uninstall journal identifies the action, game
installation, package and staged file/directory operations. Recovery uses
journal evidence and actual disk state, not a mutable bucket definition.
Pending transactions block conflicting managed writes until resolved.

### Deploy tool and generated file

A **Deploy tool** is an external executable that a game module declares in
`module.json`. It is game software, not managed content: Rust validates its
path, bounds its run and snapshots the declared outputs, and the tool runs with
the user's rights without an OS sandbox.

A **Generated file** is a file inside a declared deploy output that the tool
wrote and Modn recorded with its BLAKE3 digest. Generated files are reported and
never claimed: they have no managed package, no profile and no priority, so
uninstall, conflicts and profile switching ignore them. `scan` marks them
generated and `doctor` reports drift in them. A deploy never adopts an existing
unmanaged file and never enters `managed_files`.

### Deploy snapshot and pending deploy

A **Deploy snapshot** is a copy of the declared outputs, taken before the tool
runs, in `<state_root>/deploy-<id>/`. It holds a manifest of the files, their
digests and the directories that existed, plus the exact bytes of every file. It
restores the pre-deploy state after a failure, a timeout, a cancellation,
`modn recover` or `modn undo`. Modn keeps the newest three snapshots per
installation; an undo of a pruned deploy is refused with
`DEPLOY_SNAPSHOT_MISSING`.

A **Pending deploy** is the journal record of a deploy or a deploy undo: the
snapshot name, the tool, its arguments and the outputs. It commits before the
tool starts, so a crash always leaves the evidence to restore. A deploy writes
no history record until its snapshot, diff and generated rows commit together.

### Operation history

A durable record of one committed install, update, uninstall, profile switch or
deploy. For a switch it lists the files the switch changed and no release data.
It names the game installation and per package the mod ID, package IDs and release
sides before and after, each release's qualified catalog identity and declared
dependencies, conflicts and native-injector flag when recorded, source
descriptor, the archive BLAKE3 pin, and every owned file the
operation created, replaced or removed with its content digest before and
after. A record written by an undo also names the operation it reversed. History is evidence for undo, not an
ownership claim: it never grants authority over a file. The record is committed
in the same SQLite transaction as the ownership change it describes, so
rollback, cancellation and recovery leave no disagreeing record.

A deploy record has one synthetic package named `deploy` and no release side.
It lists the generated paths the deploy created, replaced or deleted. Its
inverse restores the snapshot and never runs the tool again, and that undo
writes its own deploy record, so an undo of an undo is possible.

Lua modules may invoke powerful game-specific integrations. Do not represent
those external effects as a committed managed Rust transaction unless they
actually used Modn's managed-install path.

## Current implementation mapping

[persistence.md](data-model/persistence.md) maps every entity on this page to
its `state.sqlite` table, its file in the manager profile, or its directory
under the data directory. It also defines the installation roots, the state
schema, the approvals table and the bucket package layout.

Generated files live in `generated_files`, keyed by
`(game_path, root, path_key)`, with the deploy operation ID, BLAKE3 digest and
size. They carry no package ID, so no ownership table, claim or profile
consults them. Pending deploys live in `pending_deploys`, keyed by their
pending transaction ID, and name the snapshot under `<state_root>/deploy-<id>/`.

## Invariants for future changes

1. Preserve game ownership and pending-transaction evidence.
2. A catalog update cannot silently install, uninstall or update mods.
3. First-party Lua policy remains in `main`; trusted third-party policy comes from trusted signed catalogs or local `--trust` registration and uses a separate versioned registry.
4. Development override paths never persist or silently fall back.
5. Normal install cannot claim pre-existing files. Explicit adoption requires acknowledgement and exact archive-byte verification.
6. Failed installation and recovery preserve unmanaged game content.
7. Never add a per-game Rust core adapter.
8. Keep manager state outside game installations.

## Explicit lifecycle and acquisition extensions

[sources.md](sources.md) specifies Git catalog revisions, digest-based cache reuse and pinned GitHub release acquisition.
[lifecycle.md](lifecycle.md) specifies acknowledged file adoption and approved cleanup of modified owned files.
Adoption commits individual ownership without writing game bytes. Cleanup retains journals, backups and recovery checks.

### Trusted module registration and trust

Manager-owned paths come from one manager roots value. It holds the shared data
directory, the profile selected by `--state-dir`, the archive cache and the
development module source. A command resolves it once and passes it to core
functions. The official `main` copy, the state database, bucket registrations
and module registry follow the profile. Without `--state-dir` the profile is the
shared data directory, so the locations are unchanged. With `--state-dir`, the
profile is self-contained and holds its own `main` copy. Code does not select a
directory per thread.

`module register <source> --trust` imports a validated third-party module release.
The manager profile stores its identity, API version, exact content digest
and source. The profile is the folder that holds `state.sqlite`, so `--state-dir`
selects it; without `--state-dir` it is the runtime data directory. The registry is
independent of development source overrides. A catalog sync imports a trusted bucket's releases into the same
registry. Official game IDs retain priority and cannot be imported from a trusted
bucket or registered locally. Changed bytes fail verification.

A bucket is a module source when it is `main`, or when a signed Git or ZIP
catalog has a `module_trust` record for its pinned signer. Module trust belongs
to the pinned signer of the registration, whatever the source kind. A rotation
moves the trust record to the new signer; a revocation clears it. Any other
signer key change ends trust. Modules from other buckets are ignored at sync and
refused at use. Doctor reports `MODULE_HIDDEN_BY_OFFICIAL` for a catalog module that `main`
hides, and `MODULE_SOURCE_UNTRUSTED` for a retained module whose bucket is no
longer trusted. Unversioned entries from earlier releases are refused; remove and
register the module again. Removal leaves game files and ownership intact.


## Companion and desktop boundaries

The local MCP companion fixes its CLI backend, manager state, and approved filesystem roots at startup.
Server `--allow-writes` and per-request `approved: true` authorize ordinary installation or uninstall.
It exposes neither adoption nor forced cleanup.
The Tauri 2 desktop belongs to the root workspace, with Windows-only Tauri dependencies.
It runs ordinary installation, update, strict uninstall and undo through the CLI in one click.
It passes a native-injector or executable approval only after the user allows that mod.
Neither surface derives ownership from scan results, and the MCP companion grants no executable approval.
See [MCP scopes](mcp.md) and [desktop configuration](desktop.md).


## Explicit lifecycle commands

`adopt <archive> --acknowledge --yes` records matching manual files in the existing managed-package and file-ownership tables.
It records archive provenance without catalog identity or dependency links. No schema field distinguishes adoption from installation.
The read-only preview reports pending byte, content, and ownership verification.
`uninstall <selector> --force --yes` resolves one managed package and removes only its recorded files.
It preserves unrecorded descendants and retains exclusive directories. Normal uninstall remains strict.
The cleanup journal records current bytes for rollback and recovery.
See [lifecycle contracts](lifecycle.md) and [MCP startup](mcp.md).
