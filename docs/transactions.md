# Transactions and recovery

## Ownership and recovery

The Cyberpunk Lua policy prefers an **exclusive mod folder** for new CET, RED4ext, and mod-specific redscript subdirectories when their shared parent already exists. Modn owns the entire newly created folder: uninstall quarantines and deletes it, including changed files and runtime-generated content. Do not place unrelated personal content in these folders. Pre-existing mod directories cannot be claimed wholesale; loose archives, tweaks and XML mappings use conservative file-level ownership. An exclusive claim never overwrites a pre-existing folder. Modn records the operating system's directory-object identity in its SQLite ledger (on Linux this requires a supported filesystem birth timestamp, not just a reusable inode). A transaction prepares each new folder at a same-volume staging name, persists that identity, and then activates it by rename. Recovery checks the directory object rather than a file marker, so interrupted cleanup remains restartable without hashing runtime contents.

`uninstall` and standalone archive installs require explicit `--yes` approval; catalog installs accept `--yes` or an interactive confirmation. The manager stores file hashes and ownership in SQLite in the state directory. It rejects unmanaged destinations, linked paths, unsupported mod layouts, encrypted archives, oversized content, and attempts to uninstall modified files. A managed destination that another enabled package owns is allowed and becomes
a recorded override. The new package wins by priority and the old owner keeps a
shadowed claim. Installation verifies archive content into manager-owned
staging before creating game files; destination creation uses exclusive hard
links rather than replacing unmanaged files. Backups/witnesses remain until the SQLite ownership update commits. An interrupted transaction blocks further writes until `modn recover --yes` can safely roll it back or finish cleanup. If a witness or owned file was modified, recovery deliberately fails without deleting it; resolve that state manually before continuing.

The transaction executor is game-agnostic: Rust callers may submit an explicitly approved `InstallPlan` to `Store::install_operations_zip` for any real installation root. Under the exclusive store lock it independently re-inspects the archive, verifies archive hashes and all source sizes, validates destinations, collisions, executable payloads, ownership conflicts, and size limits before staging. The ownership ledger, rollback, crash recovery, and uninstall operate on generic installation roots. The CLI now resolves installation operations from Lua; no Cyberpunk-specific Rust installation planner or legacy compatibility adapter remains. ZIP and 7z extraction are supported. REDmod deployment is a separate operation: `modn deploy` runs the module's declared tool, and a `mods/` payload is still not an install package. CET/RED4ext `.dll` plugin files are permitted within the recognized plugin layout, but neither Modn nor its preview executes them or certifies their compatibility; prohibited executable payloads remain blocked unless explicitly approved as an exact tool path by the caller.

Each committed install records the installation's game root in manager state. Install, uninstall, update and `modn recover` resolve the game root through that record. If the recorded root no longer exists, is a link or junction, or now resolves to a different canonical path, for example because a parent folder was moved and replaced by a junction, the operation refuses before it writes any file or state. Restore the folder at its recorded path, then run the command again. Interrupted installs roll back as before.

Transactions are **recoverable** rather than one single filesystem-wide atomic visibility event; during a multi-file operation, some files may briefly appear before all are committed. Hard links must be supported by the game volume. This implementation does not perform runtime or compatibility verification (only framework marker presence checks), automatic adoption, migration, or automatic recovery. A deploy is not an install: it writes generated files, and Modn does not run it automatically after an install, update or uninstall. Package updates use the same journals; see [Pinning and updating mods](updating.md). Always try it on a disposable game fixture before testing against a real game.

## Catalog install entry points

`Store` installs catalog releases through two entry points. `Store::install_catalog_release_with_permissions` installs the plan that the caller reviewed. `Store::install_catalog_release_planned` takes a re-planning closure instead. Under the transaction lock, after the idle check and after the archive inspection, it passes the archive path to the closure and installs the `InstallPlan` that the closure returns. A closure error propagates unchanged and writes no game file, ownership row or journal entry. Both entry points share the same install path (`install_locked`), so the archive, ownership, conflict and dependency checks and the journal treatment are identical. The closure runs while the lock is held, so a caller can compare a fresh plan with the plan the user saw before any write.

Standalone Nexus installs use `Store::install_operations_zip_with_nexus` for a
reviewed plan and `Store::install_operations_zip_with_nexus_planned` for a plan
rebuilt under the transaction lock. The provenance commits in the same SQLite
transaction as ownership. Rollback, uninstall and undo remove or restore it
with the package. The record stores no API key, nxm grant value or download
URL.

`catalog_pipeline::commit_plan` is the one routine above those entry points. It takes a `CatalogPlan`, a separate `Consent`, the acquisition seams and an already-open writable `Store`. A plan alone never commits. The routine refuses a blocking plan, acquires each missing release through `ArchiveCache::acquire_release` before any lock, and calls the transaction layer once: one release through `install_catalog_release_planned`, several through `install_catalog_stack`. Each closure runs the game module preview under the lock and compares a fresh `PlanDigest` with the consent. A mismatch is a `StalePlan` error with code `PLAN_STALE` and no write. The routine stages each release's needed approval before the call. The SQLite transaction that commits the release's ownership change stores that approval, limited to the executables the release places. A stack stores its approvals in the transaction that finishes the stack. If the approval write fails, the ownership change rolls back with it. The routine opens no second write path.

A stack commit re-previews every member before its first member is written. A stale digest therefore refuses with no member written. A later failure keeps the stack rollback described above.

## Catalog update entry points

`catalog_pipeline::plan_update` plans one update from the selected target release, one catalog snapshot, the read-only store, the archive cache and the supplied `--file` archives. The plan records the installed package with its pinned flag, recorded digest and source; the installed version; the replaced paths; the up-to-date flag; each dependent with its recorded requirement and whether it accepts the target; and every refusal that gates a commit. A pinned package, an unresolved install order, an unready dependency, a blocking dependent, an uncovered native injector and a release with no archive and no downloadable source are refusals, not prompts. The function never prompts, downloads, runs a game module or writes.

`catalog_pipeline::preview_catalog_update` runs the game-module preview with the installed release's files and exclusive folders marked as replaced, through the same `planning` entry points as an install. `catalog_pipeline::review_update` sequences the update download confirmation, archive acquisition and re-planning before consent, and `catalog_pipeline::prepare_update_consent` resolves the target's capabilities, runs the update confirmation and returns the separate consent. The command supplies the prompt seam and output. `catalog_pipeline::preflight_native_injector` derives the native-injector refusal from the plan for both install and update.

`Store::update_catalog_release_planned` is the re-planning entry point for updates. Under the transaction lock, after the idle check and the pinned-target check, it inspects the archive, passes it with the installed package and read-only state to a closure, and commits the returned plan through the same withdraw-then-install path as `Store::update_catalog_release`. The old release's withdraw and the new release's install stay one recoverable operation, and the lock, journal and ownership writes stay in `transactions/`.

`catalog_pipeline::commit_plan` dispatches `PlanKind::Update` to that entry point. It refuses a blocking plan, acquires each missing release only through `ArchiveCache::acquire_release` before the lock, repeats the consent checks, and compares a fresh `PlanDigest` under the lock. A mismatch is a `StalePlan` error with code `PLAN_STALE` and no write. A plan that is up to date commits nothing and returns `CommitOutcome` with `up_to_date` set.

## The commit point and cancellation

An install, update, uninstall or download may report progress and accept a
cancellation request. The **commit point** is the `commit` event: the moment
the transaction starts to change game files or the records that own them.

- **Install:** the commit point is before Modn records the content root and
  before it creates any game file or ownership record. Extraction, verification
  and staging happen before it in manager-owned staging.
- **Stack install:** each member extracts, verifies and stages before its
  files are placed, and the single `commit` event arrives once all members
  are staged and ready to finalize the stack. A cancellation before that
  `commit` point rolls back every member already installed by the stack and
  leaves game files, manager state and ownership records as they were.
- **Update:** the commit point is before Modn creates the new release's files.
  The old release moves aside under a pending uninstall journal before that;
  a cancellation before the commit point restores it.
- **Uninstall and forced cleanup:** the commit point is before Modn
  quarantines the first owned file.
- **Profile switch:** the commit point is before Modn sets the active profile
  and replaces the winner rows. A cancellation before it restores every
  quarantined path.
- **Download:** the commit point is the digest check that renames the
  complete partial file into the verified cache entry. A cancelled download
  removes the partial file and keeps no entry.

Modn checks for cancellation between chunks of one large ZIP or 7z member and
while it hashes owned files in the update withdrawal and the uninstall
preflight, so a cancellation does not wait for one large file to finish.

Before the commit point, a cancellation stops the operation with
`CANCELLED`, rolls back staging or a withdrawn release, and leaves the game
files, manager state and ownership records as they were. From the commit
point on, Modn ignores cancellation and finishes, or rolls back, the
operation as it does without one. [cli.md](cli.md#progress-events-and-cancellation)
defines the CLI protocol and the event schema.

## Deploy transactions

A deploy is a managed operation over an external tool. Modn does not own the
tool's writes in the way it owns an installed file, so it snapshots the declared
outputs first and can put the game back exactly as it was.

The journal action is `deploy`. Before the tool starts, Modn:

1. takes the store lock and refuses a pending transaction with
   `PENDING_TRANSACTION`;
2. copies every regular file inside the declared outputs, with its BLAKE3
   digest, and the set of directories that already exist, into
   `<state_root>/deploy-<id>/`;
3. writes one `pending_transactions` row with action `deploy` and one
   `pending_deploys` row that names the snapshot, the tool, its arguments and
   the outputs, in one SQLite transaction.

A link or reparse point inside an output is refused with `DEPLOY_OUTPUT_UNSAFE`
before any copy. From step 3 a crash leaves recoverable evidence.

The tool then runs with the installation root as its working directory, with a
null stdin and piped stdout and stderr. Modn confines the whole process tree: a
Windows job object or a Unix process group stops the tool and any helper it
started. It keeps at most 64 KiB of each stream and marks a truncated stream.
The deadline is the module's `timeout_seconds`, or the lower `--timeout` value.
A `cancel` line under `--progress json`, Ctrl-C, `SIGTERM`, `SIGHUP` or a
Ctrl-Break event cancels the run before the commit point with `CANCELLED`.

**Modn does not sandbox the tool.** It runs with your user rights and can read
and write anything you can. Modn detects a changed path inside a declared output
only. It refuses a link or an escape there with `DEPLOY_OUTPUT_UNSAFE`, and it
refuses an output file that a managed package owns. A write outside the declared
outputs is not detected or reversed. Treat a deploy tool as trusted game
software.

On a non-zero exit, a timeout, a cancellation or a run that cannot be prepared,
Modn restores the snapshot, deletes the pending rows and the snapshot directory,
and reports `DEPLOY_FAILED` or `CANCELLED`. A process tree that Modn cannot
confirm stopped is the exception: it keeps the snapshot and the journal and
reports `DEPLOY_PROCESS_TREE_NOT_STOPPED`, so `modn recover` can finish the
restore.

On success, one SQLite transaction replaces the `generated_files` rows of the
installation with the post-run set, writes one `deploy` history record and
deletes the pending rows. The snapshot stays for undo. Modn then keeps the
snapshots of the newest three deploys of that installation and deletes older
ones; a prune failure does not fail the committed deploy. An undo of a pruned
deploy is refused with `DEPLOY_SNAPSHOT_MISSING`. Each retained snapshot costs
one copy of the declared output trees, so a large output grows the state
directory.

An undo of a deploy uses the journal action `deploy_restore`. It verifies the
target snapshot, snapshots the current outputs as the before-state of the undo,
restores the target bytes through the journal, and commits a new `deploy`
history record. A crash during the undo is restored by `modn recover`, which
handles both actions with the snapshot named by `pending_deploys`.

Generated files never enter `managed_files`, so uninstall, conflicts and profile
switching ignore them. `modn scan` marks them `generated` and `modn doctor`
reports drift in them; see [inventory.md](inventory.md).

## State schema 10

The current manager schema is version 10. It adds the `nexus_provenance`
table to the version 9 schema, which added the `generated_files` and
`pending_deploys` tables. A writable open creates the
current schema in one transaction. An earlier or later version is refused at
read-write and read-only open, and Modn does not read or change the database.
There is no migration path.

A state database written by an earlier build, including version 9, must be
resolved before this build reads it: run `modn recover` with the earlier build
first if a transaction is pending, then move `state.sqlite` aside to start a new
state. The files Modn installed stay on disk but are no longer tracked. See
[history.md](history.md#storage-and-consistency) and
[the data model](data-model/persistence.md#state-schema).

## Profile switch transactions

A profile switch uses the journal action `profile-switch`. It re-runs its
read-only plan under the transaction lock, then stages every written member
from the package archive. Staging verifies each member before the journal
appears. The journal records:

- `pending_transactions` with action `profile-switch` and status `pending`.
- `pending_profile_switches` with the installation and the from and to profile
  names.
- `pending_files` for every path the target profile writes.
- `pending_overrides` for every path the switch removes or replaces, with the
  old package, digest and size.

Execution quarantines each removed or replaced path as a hard-link `.old`
witness. It writes each new path through a `.tmp` witness and verifies the
digest. The commit point is the `commit` progress event, checked once more
before the commit. One SQLite transaction then sets the active profile, replaces
the winner rows and writes the history record. A cancellation before the commit
point returns `CANCELLED` and rolls back. A failure before it uses the same
recovery path.

Recovery of the `profile-switch` action reads the journal and its witnesses:

| Crash point | Evidence | Recovery result |
|---|---|---|
| Before the journal | No pending row | Reports 0. The old profile stays active. |
| After the journal, before a move | Pending journal, no witness | Deletes the journal. The old profile stays active. |
| After some quarantines | Pending journal, `.old` witnesses | Restores every `.old` path and removes every `.tmp` witness. The old profile stays active. |
| After all moves, before the commit | Pending journal, new bytes at each destination | Restores every replaced or removed path and removes every created path. The old profile stays active. |
| After the commit, before cleanup | Journal status `committed` | Keeps the new profile and new bytes. Removes witnesses and staging. |

A destination that matches neither journaled digest is never overwritten.
Recovery keeps it and reports `CONFLICT`, so the journal waits for a decision.
Profile enable, disable, apply and the uninstall restore use the journal actions
`profile_toggle` and `profile_apply`, or the uninstall journal with
`pending_restores`. `modn recover --yes` resolves all of them with the same
rules.

## Operation history at the commit point

The commit transaction that records ownership also writes one operation
history record: the new package or the removal, plus the file digests before
and after. A failed history insert fails the transaction, so ownership and
history share one outcome. An installation stack commits each member's
ownership first and writes its single record in the transaction that removes
the stack marker; recovery rolls back an unfinished stack and writes no
record. An undo uses the same paths: a removed install or a restored release
writes its own record with the target's ID in `undoes`, and a failed
multi-package undo rolls back or writes nothing. See
[operation history](history.md).

An undo of an install removes each package under its own journal. The journal
IDs share a prefix and carry the member index, so recovery replays the members
in member order, and the ownership commit and history record stay shared.

## Directories Modn creates

An install creates the missing parent directories of its files. Modn
journals each one before it creates it, with the directory's native identity
(volume and file index on Windows, device, inode and birth time on Linux).
The install's commit moves these records into a per-game ledger of
directories that Modn created. Uninstall, rollback, stack rollback and
`modn recover` remove a recorded directory deepest first, and only in these
cases:
- it is empty
- it is still a real directory, not a link
- its identity still matches

A directory that holds other content stays recorded; a later uninstall or
`modn recover` removes it once it is empty. A directory that was replaced is
forgotten and left alone. A directory that existed before Modn is never
recorded, so Modn never removes it, even when it is empty. The ledger belongs
to the game, not one package, so directories that several packages share stay
until the last file in them is gone.
A record without an identity proves
nothing: a crash may have come before the `create_dir`, and another tool may
have made the directory since. Modn forgets such a record and never acts on it.
An identity read that fails, rather than returning a different value, fails the
operation or recovery without deleting the record.
So on platforms without a native directory identity, Modn records nothing and
leaves the directories, as before. A staged install directory without a
recorded identity is removed only while it contains nothing but real
directories; a file in it fails recovery. Recovery prunes only a game root
that is still a real directory at its recorded canonical path. On Linux, directory
records are case-sensitive. A directory that a rolled-back install created but
that still holds content moves into the ledger, so a later prune can remove it.
`modn game remove` ends the records for that game.

## Explicit lifecycle extensions

[Managed lifecycle](lifecycle.md) describes acknowledged adoption and approved cleanup of modified owned files.
Normal installation still rejects existing unmanaged destinations. It allows a
managed destination and records the previous owner as a shadowed claim. Normal
uninstall retains strict integrity checks.
