# Installing mods

## Catalog and standalone installs

Catalog installation needs every source with its exact pin from the manifest.
An archive source pins BLAKE3 and names its `archive_format`. A `git` source
pins a commit instead, and Modn fetches it and packs the archive itself.
Modn downloads an `https`, `github-release` or `nexus` source itself. A
`manual` source is never downloaded: supply it with `--file`, and without it
Modn names the file to get. Standalone
`modn install <archive.zip|archive.7z>` needs no catalog entry and uses
the existing Lua planner and Rust ownership transaction. `--dry-run` previews
without game writes. A catalog install in an interactive terminal shows what
it will write and asks `Install? [y/N]`; scripts and `--json` must pass
`--yes`. Standalone archive installs always require `--yes`.
A standalone `--dry-run --json` prints the read-only installation plan
document: every plan field plus `review_identity`. The identity is a
lowercase hex BLAKE3 digest of the plan. `--yes --review <identity>`
installs only when the fresh plan has the same identity. Otherwise the
install is refused with `PLAN_STALE` and writes nothing. `--review` does not
apply to cataloged mods. `--progress json`
streams phases and accepts a `cancel` line on stdin before the commit point;
see [cli.md](cli.md#progress-events-and-cancellation). Each catalog
dependency must be installed with its pinned digest and intact managed
content, or be installed in the same command. Installation re-checks this
while holding the transaction lock. Each catalog installation records its `bucket/game/mod` provenance and
the managed packages that satisfied its dependencies, in the same SQLite
commit as its ownership. `modn uninstall` refuses to remove a recorded
dependency while a dependent managed package remains; uninstall the dependent
first. Standalone archive installs and packages installed before this record
existed carry no dependency links.

An install joins the active profile of the installation at the next priority.
Registering an installation creates an active `default` profile, and an install
creates it when it is missing. An install may claim a path that another managed
package already owns. The new package wins the shared path by priority, and the
previous owner keeps a shadowed claim. The preview lists the overridden paths.
Modn never overwrites an unmanaged file, and manifest-declared `conflicts`
remain hard refusals. A second install of an archive that the installation
already holds is refused with `ALREADY_INSTALLED`; uninstall that package
first. See [profiles.md](profiles.md).

## Plan, consent and commit

A catalog install runs in three steps. The core planner builds a typed plan
that lists the order, the archives, the dependency and conflict facts and any
refusal. The plan is data: it writes nothing and it authorizes nothing. A dry
run stops before the commit and previews the selected archive when one is
already available.

After its prompts, the command builds a separate consent value. The consent
records the plan digest the user reviewed, the native-injector allowance and
the approved executable paths. No plan converts into a consent, and a consent
for another plan is refused. The core sequences the prompts, acquisition,
re-planning and capability resolution for a release, a stack or an update
(`prepare_release_consent`, `prepare_stack_consent`, `review_update` and
`prepare_update_consent` in `catalog_pipeline`). The core also derives the
native-injector preflight refusal from the plan (`preflight_native_injector`).
The command supplies the prompt text, the fresh plan after acquisition, the
writable store and the output.

`commit_plan` checks the consent and refuses a blocking plan. It acquires every
missing archive through the verified cache before it takes the transaction
lock. It then runs the game module preview again under the lock and compares a
fresh plan digest with the consent. A mismatch returns `PLAN_STALE` and writes
nothing. A single release uses the re-planning install entry point. Several
releases use one stack transaction and install in dependency order. A stale
stack plan is refused before any member is written. Stored approvals are
recorded only after the transaction returns.

## Dependency plan

`modn install <mod> --dry-run` also reports a read-only dependency plan.
It lists every dependency of the mod, transitively, in install order. The
plan resolves dependencies in the mod's own bucket and game. A cycle or an
unknown dependency ID fails the dry run. Each dependency has a state:
`ready` (managed with the pinned digest and intact), `damaged` (pinned digest
but drifted content), `other_release` (recorded from the same catalog mod
with another digest) or `missing`. Missing dependencies name their artifact
source. Without the archive, the dry run tells you how to get it: a
download-capable source says when you install it, and a `manual` source asks
for `--file`. JSON `plan` is `null`. JSON adds `dependencies` and `dependencies_ready`. Each
dependency also shows its `blake3` digest and the supplied `archive`, if one
matches. The digest is `null` when Modn does not know it yet, such as a Git
source before a fetch. The plan writes nothing.

## Download during a dry run

A dry run never downloads by default. Add `--download` to fetch the missing
archives of the mod and its missing dependencies into the verified
download cache first, including `https` and `nexus` sources. The dry run
then shows the file plan, and a later install reuses the cached archives.
`--download` writes only to the cache, never to the game, and applies only
with `--dry-run`. `manual` sources still need `--file`. A `nexus` source
needs an API key, and a free Nexus account also needs `--nxm`. See
[sources.md](sources.md).

## Install a stack

To install a mod with its missing dependencies, pass `--file` once for each
`manual` archive, in any order. Modn downloads or reuses the other sources.
A free Nexus account also passes the matching link with `--nxm` for each
Nexus download. Modn matches each archive to a release by BLAKE3 pin and refuses an archive that
no release in the installation pins. When a `manual` archive is missing, Modn
names it and writes nothing. One confirmation, or `--yes`, approves the whole stack. With `--yes`,
each executable that a stack manifest declares also needs `--allow-executable`,
unless a stored approval covers it.
Modn installs the stack in dependency order under one transaction lock. The
game policy plans each package after the packages before it are installed.
Each package keeps its own ownership record, provenance and dependency links.
If any package fails, Modn uninstalls the packages that this command
installed, newest first. Rollback, like `modn uninstall`, also removes the
parent directories that Modn created, once they are empty. Two
dependencies that pin the same archive digest install it once. If the process stops before the stack completes,
other writes are refused until `modn recover --yes` uninstalls the stack's
packages. A damaged dependency or another installed release is never replaced:
the install fails until you restore or uninstall it, or replace it with
`modn update`.

## Native-injector and executable approval

A catalog manifest sets `native_injector: true` when its archive places native
code in the game process. It may also declare the tool executables its archive
installs, for example redscript's `engine/tools/scc.exe`. A declaration only
lets Modn name them; it never approves them. Modn asks once per mod and game
installation. An install or update whose release capabilities the stored
approval covers proceeds without a flag. Uninstall keeps the approval, so a
reinstall of the same release needs no flag.

Modn stores an approval in the same SQLite transaction as the install or update
that needs it, so an installed mod always has its approval. A stack install
stores its approvals when the whole stack commits. A cancelled, refused,
dry-run or rolled-back operation stores nothing. A release that drops a native
injector or an executable does not shrink the approval.

A release that adds a capability the stored approval does not cover is refused.
A new native injector returns `NATIVE_INJECTOR_NOT_ALLOWED`; a new executable
path returns `APPROVAL_REQUIRED`. A command run without `--dry-run` refuses an
uncovered native injector from the plan before archive, prompt, download or
write work (`preflight_native_injector`). The JSON error names the mod ID and
the uncovered capabilities. Pass `--allow-native-injector`, or
`--allow-executable <path>` for each new executable, to approve the release.
The successful operation widens the stored approval. An interactive terminal
can also confirm new executable paths. `--yes` never approves them by itself.

`install --dry-run --json` reports `approval.required`,
`approval.covered_by_stored_approval`, the stored approval and the uncovered
capabilities. An executable the manifest does not declare stays blocked unless
`--allow-executable` names it. Adoption and forced cleanup keep their own
explicit confirmation.

Each catalog install or update retains one bucket snapshot for release selection, dependency pins, conflicts and published versions. Bucket edits during a prompt do not change that command's selected evidence.

## Pinned release providers

Catalog manifests can select an exact GitHub repository, release tag and asset name with `github-release`.
A manifest can also pin a Nexus Mods file with `nexus`. It names the game domain, mod ID, file ID and file name.
The archive BLAKE3 pin and `archive_format` remain required for both kinds.
Ordinary previews make no provider request.
Explicit installation or `--dry-run --download` permits acquisition. See [sources.md](sources.md).
