# Command reference

## Commands

Game registration, mod installation and bucket management use separate commands:

```sh
modn game detect --json
modn game detect --register
modn game add cyberpunk-2077 --path "/path/to/game"
modn game add cyberpunk-2077 --src "./local-module" --path "/path/to/game"
modn game list
modn game remove cyberpunk-2077
modn play cyberpunk-2077
modn play cyberpunk-2077 --path "/path/to/game"
modn deploy cyberpunk-2077 --dry-run --json --path "/path/to/game"
modn deploy cyberpunk-2077 --yes
modn deploy cyberpunk-2077 --timeout 120 --yes --progress json

modn bucket list
modn bucket update
modn update
modn bucket add community "/path/to/catalog"
modn bucket remove community
modn bucket trust-modules community --fingerprint <KEY_ID> --yes
modn bucket untrust-modules community
modn catalog keygen --out ./author-keys
modn catalog hash ./my-mod-1.0.zip
modn catalog sign . --key ../author-keys/catalog.key
modn catalog verify . --key catalog.pub

modn module discover --game stardew-valley
modn module register ./module --trust
modn module list
modn module pin <game-id>
modn module unpin <game-id>
modn module update <game-id>
modn module rollback <game-id>
modn module rollback <game-id> --to <version>
modn module remove <game-id>

modn theme check ./my-theme
modn theme register ./my-theme
modn theme list
modn theme remove night-city
modn theme select cyberpunk-2077 night-city --variant neon
modn theme reset
modn theme resolve --game cyberpunk-2077

modn search cet
modn search --game cyberpunk-2077
modn media cet --json
modn collection list --game balatro
modn collection show main/balatro/essentials --json
modn --game balatro pack export --output setup.pack.json
modn pack import setup.pack.json --dry-run
modn seed cet --yes
modn seed list
modn seed config --max-upload-rate 1048576
modn serve
modn media cet --index 0
modn install cet --file "/path/to/CET.zip" --dry-run
modn install redscript --file "/path/to/redscript.zip"
modn install cyberpunk-2077/cet --file "/path/to/CET.zip" --yes
modn install main/cyberpunk-2077/cet --file "/path/to/CET.zip" --yes
modn install main/cyberpunk-2077/example --nxm "nxm://cyberpunk2077/mods/6945/files/123456?key=...&expires=..."
modn install "nxm://cyberpunk2077/mods/6945/files/123456?key=...&expires=..." --dry-run --download --json
modn install "nxm://cyberpunk2077/mods/6945/files/123456?key=...&expires=..." --yes --review <review_identity>
modn install "./unlisted-mod.zip" --dry-run
modn install "./unlisted-mod.zip" --yes
modn install "./unlisted-mod.zip" --yes --review <review_identity>
modn fomod show "./fomod-mod.zip" --json
modn install "./fomod-mod.zip" --dry-run --fomod
modn install "./fomod-mod.zip" --yes --fomod=choices.json --review <review_identity>
modn install <mod> --allow-native-injector --yes
modn update cet --dry-run
modn update cet --yes
modn update example --nxm "nxm://cyberpunk2077/mods/6945/files/123457?key=...&expires=1700000000" --yes
modn auth nexus set
modn auth nexus login
modn auth nexus status
modn auth nexus clear
modn pin cet
modn unpin cet
modn update community/test-game/example --version 1.0 --file "./example-1.0.zip" --yes
modn list --json
modn history --json
modn uninstall <managed-package-id> --yes
modn uninstall cet --dry-run
modn uninstall codeware --include-deps --yes
modn uninstall red4ext --cascade --yes
```

`modn install` resolves mod IDs only, not games. Narrow a name by
`game/mod` or `bucket/game/mod`. Interactive terminals prompt for colliding
mod IDs; noninteractive invocations return candidates (structured JSON errors
under `--json`). `modn search` matches mod ID or display name and accepts
global `--game`.

## FOMOD installers

`--fomod` installs a standalone archive through its `fomod/ModuleConfig.xml`
installer. The archive must hold exactly one installer, at its root or in one
top-level folder. Modn reads the XML as untrusted metadata and never runs
installer scripts.

Bare `--fomod` takes the default options. A group's defaults are its required
and recommended options. A group that needs an option and has no
recommendation takes its first usable option. `--fomod=FILE` takes the
options that a JSON selections file names:

```json
{"steps": {"Main": {"Size": ["Small"]}, "Patches": {"Patch": []}}}
```

Each key names a step, then a group, then the chosen options. A group that the
file omits takes its defaults. Modn refuses these selections with
`INVALID_ARGUMENTS`:

- a selection that breaks the group rule (exactly one, at most one, at least one, or all);
- an unknown step, group or option, or a name that the installer uses twice;
- a `NotUsable` option, an omitted `Required` option, or an option chosen twice;
- a selection for a step that earlier choices hide.

Modn evaluates steps, groups and options in the installer's `order`. Flags
that a step sets apply to the steps after it and to the conditional installs.
A higher `priority` replaces a lower one at the same destination; at equal
priority, the later item wins. Modn refuses an installer that uses a condition
other than `flagDependency`, such as `fileDependency` or `gameDependency`. It
also refuses an installer that copies one archive file to two destinations,
or whose paths leave the archive.

The selected game module then plans the installer output as an ordinary
archive layout. Each planned source names the real archive entry, so install,
ownership, conflicts, rollback, recovery and undo work as for any archive.
`--dry-run` prints the choices; under `--json` they are in `fomod_choices`
beside the plan document. Use the plan's review identity with `--review`.
`--fomod` refuses `--allow-executable`, and any executable member in the
archive blocks the plan. Catalog installs and updates do not show FOMOD
choices yet; the desktop shows them for a local archive. A direct `nxm://`
install takes `--fomod` and `--fomod=FILE` for its downloaded archive.

`modn fomod show <archive>` describes the installer for an option wizard. It
reads the archive and writes nothing. Its JSON has `installer` (the config
entry), `steps`, `defaults` and `defaults_error`:

- Each step has `name`, `visible` and `groups`. `visible` is null for a step
  that always shows. Otherwise it is a condition.
- Each group has `name`, `rule` and `options`. `rule` is `exactly_one`,
  `at_most_one`, `at_least_one`, `all` or `any`.
- Each option has `name`, `default_type`, `type_patterns`, `flags` and
  `files`. A type is `required`, `recommended`, `optional`,
  `could_be_usable` or `not_usable`. Each pattern has a `condition` and a
  `type`; the first pattern that holds sets the type. `flags` lists the
  `name` and `value` that the option sets. `files` counts its file and folder
  items.
- A condition is `{"flag":{"name","value"}}`, `{"all":[...]}`,
  `{"any":[...]}` or `{"unsupported":"<kind>"}`. An empty flag value means
  that the flag is not set.
- `defaults` lists the choices that bare `--fomod` makes, as `step`, `group`
  and `plugins`. When the defaults cannot install, `defaults` is null and
  `defaults_error` gives the reason, such as an unsupported condition.

A wizard builds the `--fomod=FILE` selections from this schema, then checks
them with `modn install <archive> --fomod=FILE --dry-run`. An archive without
an installer fails with `INVALID_ARGUMENTS`; other failures use
`INSPECT_FAILED`. With `--if-present`, such an archive prints `null` under
`--json` and the command succeeds.

## Progress events and cancellation

`--progress json` streams machine-readable events for `install`, `update`,
`uninstall`, `undo`, `deploy` and `profile switch`. Each event is one JSON
object on one line on **stderr**. The command's normal output on stdout is
unchanged, including under `--json`. Progress mode never prompts, so pass
`--yes`, or use `--dry-run` to preview.
It also reports failures as the JSON error object described under
[Error codes](#error-codes), without the human `error:` prefix.

An install, update or uninstall reports these phases in order:

| Event | Meaning |
|---|---|
| `{"phase":"resolve"}` | The command starts to resolve its target and plan. |
| `{"phase":"download","package":"<reference>","bytes":<n>,"total":<n>}` | An archive download advanced to `bytes`. `total` is the expected size, or `null` when the source does not state it. |
| `{"phase":"extract","package":"<reference>"}` | Modn extracts the archive into manager-owned staging. |
| `{"phase":"stage","package":"<reference>"}` | Modn verifies the staged content and records the staged transaction. |
| `{"phase":"commit","package":"<reference>"}` | The commit point: Modn starts to change the game. |
| `{"phase":"result","outcome":"succeeded"\|"failed"\|"cancelled","error":"<CODE>"}` | The operation ended. `error` is absent on success. |

`package` is the catalog reference, or the managed-package ID when the package
has none. A stack install reports download (when fetched), extract and stage
events for each package, followed by a single `commit` event once all members
are in place before finalizing the stack. A `git` source reports one download phase for its fetch and
pack; a verified cache hit reports none. A profile switch reports `resolve`,
`extract`, `stage`, `commit` and `result`, without a download or `package`
value. [transactions.md](transactions.md) defines the commit point.

A deploy reports `resolve` and `result` only, because its work happens inside
the tool. A `cancel` line stops a running tool before the commit point with
`CANCELLED`; after the commit point, Modn finishes the restore as it does
without a request.

Write one line `cancel` to stdin to ask the operation to stop. Modn checks the
request at the start and between phases. Before the commit point, the command
exits nonzero with `CANCELLED`, reports a `cancelled` result, and leaves game
files, manager state and ownership records as they were. A cancelled download
or Git fetch removes its partial file and keeps no new cache entry. From the
commit point on, Modn ignores the request and finishes, or rolls back, the
operation as it does without one. Close stdin when no cancellation is wanted.

Ctrl-C (`SIGINT`), `SIGTERM` and `SIGHUP` on Unix and a Ctrl-Break console event
on Windows use the same cancel path. The handler cancels one process-wide token and does
nothing else. A running Git fetch or clone stops its whole process tree, and
the command ends with `CANCELLED` before its commit point. A second interrupt
changes nothing. When no Git runs, the handler ends the process 5 seconds
after the interrupt (deferring while a commit, rollback, or recovery critical
section is active), with status 130 on Unix and 1 on Windows.

## Catalog refresh

`modn update` without a target refreshes every catalog and changes no game
files or install state. It first refreshes the official `main` bucket exactly as
`modn bucket update` does. Then it syncs each registered Git or ZIP catalog to the
latest revision of its registered source, exactly as `modn bucket sync <name>`
does, and verifies the signature against the pinned signer. Local folder
buckets are skipped because they have nothing to fetch. A refresh never looks
up the Mainline DHT: a followed catalog refreshes from its registered hosts
and checks the followed key, as
[buckets.md](buckets.md#follow-a-catalog-by-its-signer-key) describes.

Each catalog is independent. A failing catalog is reported, the remaining
catalogs still refresh, and the command exits with a nonzero status. Human
output prints one line per bucket, then `sequence <N> accepted` for a numbered
catalog. An expired catalog adds the warning from
[signed sequence numbers](buckets.md#signed-sequence-numbers) and does not fail
the run. A refused rollback or sequence conflict names the stable code in its
line. `--json` prints one value with a `buckets` array; each entry has `name`,
`kind`, and `changed`, `skipped` or `error`, plus `sequence` and `warnings`.
A refused entry also has `code`.

The options for one installed mod need a target and are refused without one:
`--version`, `--file`, `--path`, `--game`, `--nxm`, `--dry-run`, `--no-cache`,
`--download`, `--allow-executable` and `--allow-native-injector`. A refresh always
fetches, so `modn update --dry-run` is refused rather than ignored. Use
`modn update <target>` to replace one installed catalog mod as before.

## Catalog authoring

`modn catalog` creates signing keys and signs, verifies and hashes a catalog
that an author distributes. It needs no manager state and registers nothing.
[catalog-authoring.md](catalog-authoring.md) shows the full publishing workflow.

```sh
modn catalog init <dir> --name <name> --title <title>
modn catalog keygen [--out <dir>] [--name <name>] [--password-env <VAR>]
modn catalog sign <dir> --key <secret-key-file> [--password-env <VAR>] [--revocation-public-key <file>] [--sequence <N|next>] [--expires <time>]
modn catalog rotate <dir> --key <secret-key-file> --new-public-key <file> [--password-env <VAR>] [--sequence <N>]
modn catalog revoke <dir> --revocation-key <secret-key-file> --revoked <key-id> --replacement-public-key <file> [--password-env <VAR>] [--sequence <N>]
modn catalog announce <dir> --key <secret-key-file> --origin <host> [--origin <host> ...] [--password-env <VAR>]
modn catalog verify <dir> --key <public-key-file>
modn catalog hash <archive> [--json]
modn catalog checkver <dir> [<mod-id>] [--update] [--keep-previous] [--json]
```

`init <dir>` writes a ready-to-sign bucket repository and exits 0. The target
must be missing or empty; a directory with any entry, including a hidden one,
is refused and nothing is written. Parent directories are created. `--name`
accepts lowercase letters, digits and dashes, at most 64 characters, and not
the reserved name `main`. `--title` must be non-empty, at most 128 bytes and
free of control characters. Both values follow the same rules that a registered
bucket applies to `bucket.json`, and a refusal writes nothing.

The scaffold holds `bucket.json` with `schema_version` 2, an empty `mods/`
directory, `PROVENANCE.md`, `templates/package.example.json`, `.gitignore`,
`.github/workflows/validate.yml` and `.github/workflows/autoupdate.yml`. The
command prints the created entries and the next steps. See
[catalog authoring](catalog-authoring.md#start-a-new-bucket) for the workflow
contents and the sample manifest.

`keygen` writes `<name>.key` and `<name>.pub` and prints the 16-digit key
fingerprint. It refuses to overwrite either file and never prints secret
material. On Unix the secret key file is owner-only. On Windows it inherits the
access control list of the user directory, so keep that directory private.
`--password-env <VAR>` encrypts the secret key with the password in that
environment variable.

`sign` writes `catalog.sig` and `catalog.pub` at the catalog root and prints the
fingerprint and the digest. It replaces `catalog.sig` atomically, so a failed run
keeps the previous signature. It refuses a secret key inside the catalog, a path
that is not a directory, an encrypted key without `--password-env`, and a wrong
password. A refusal writes nothing. `--revocation-public-key` copies the named
public key to `revocation.pub` before signing, so the digest covers it.

`--sequence <N>` writes `sequence.json` with a number of at least 1 before the
digest is computed. `--sequence next` writes the next release number: the
number in the existing `sequence.json` plus one, or 1 when the file is absent.
A published `rotation.json` or `revocation.json` that names a higher number is
a floor: `sign` uses that number, because a revision must never be older than a
statement inside it. The file is rewritten
completely from the flags, so `expires` appears only with `--expires`, except
when `sign` only raises the number to a statement's number: then it keeps the
existing expiry, which must still be in the future. A number lower than the one
already in the file or a published statement is refused and
writes nothing; an equal number is allowed. `--expires <time>` takes a strict
UTC timestamp such as
`2027-12-31T00:00:00Z` in the future, and needs `--sequence`, an existing
`sequence.json` or a numbered key statement. Without both flags the directory
is signed as before and
`sequence.json` stays untouched, unless a published statement names a higher
number. Text output then ends with a one-line hint that
a numbered catalog protects users against rollback. `--json` adds `sequence`
and, when set, `expires`.
`rotate` writes `rotation.json` and `rotation.sig` with the current signing key.
`revoke` writes `revocation.json` and `revocation.sig` with the offline
revocation key. Both refuse a secret key inside the catalog and write nothing on
refusal. Each statement describes the revision that will carry it: the number
in `sequence.json` plus one. `--sequence <N>` sets it explicitly and must be at
least that next number. Neither command writes `sequence.json`; after either
command, run `modn catalog sign` with the successor key. It signs the statement's
number and writes it to `sequence.json`.
Sync prints both fingerprints and explains how trust changes. See
[catalog authoring](catalog-authoring.md#rotate-or-revoke-a-signing-key).

`verify` checks a catalog against a public key and registers nothing. It exits 0
and prints the fingerprint on success. A numbered catalog also prints
`sequence: <N>` and `expires: <time>`; an unnumbered catalog prints
`sequence: unnumbered`. `--json` adds `sequence` and `expires`. A malformed
`sequence.json` is refused with `BUCKET_FAILED`. A wrong key names the signature
key and the expected key. A missing signature, a changed file, an added file and
a deleted file each exit nonzero.

`hash` prints the 64 lowercase hexadecimal characters of the archive's BLAKE3
digest, which is the value of the `blake3` field in a package record. `--json`
prints `{"blake3":"<hex>"}`. It streams the file and refuses a missing file or a
directory.

`checkver <dir>` reads every `mods/<game-id>/<mod-id>.json` record in a catalog
directory and reports whether the upstream selected by its
[`checkver` block](catalog-authoring.md#check-for-and-update-a-newer-upstream-release)
has a newer release. It is stateless: it creates no manager state and writes no
file in the catalog. It checks every package even when one fails, and exits
nonzero when any package reports `error`. The statuses are `up_to_date`,
`update_available`, `updated` (an `--update` wrote the new pin), `skipped` (no
`checkver` block) and `error`. Human output prints one line per package and a
summary. `--json` prints exactly one object
with `packages` and `summary`; each package has `game`, `id`, `status`, `kind`
(null when skipped), `current_version`, `latest_version` (null when unknown) and
`error` (null unless the status is `error`).

`--update` rewrites each `update_available` record, or the one package you name,
and reports it as `updated`.
For a `github-release` package it downloads the selected asset, computes the
BLAKE3 pin and writes the new `version`, source `tag` and `asset`,
`archive_format` and `blake3`. It removes `upstream_sha256`, which described the
old artifact, and warns when the record lists other sources that were not
updated. For a `git` package it writes the new commit and the `git.<commit>`
version; a git record has no `blake3`. A Nexus package with an available update
reports `error` under `--update`, because a Nexus download needs your own
authorization; check-only still works. Modn validates the new record, writes it
through a temporary file in the same directory, renames it over the old record
and re-validates it. The rewrite is minimal: key order, indentation and the
trailing newline stay as they were. A failed package leaves its record
byte-identical and does not stop the others. `--update` never reads or writes
`catalog.sig`, `catalog.pub` or any key, and prints
`Run 'modn catalog sign' and 'modn catalog verify' before you publish; checkver never changes catalog.sig.`
after it writes a record. An updated package counts only as `updated`; it never
also counts as `update_available`. Under `--update`, the human summary adds the
`updated` count.

`--keep-previous` requires `--update`. Before replacing a record, Modn writes its
exact old bytes to `mods/<game-id>/<mod-id>@<old-version>.json`. A different file
at that path is an `error` and nothing is written for the package; identical
bytes are accepted. With `--update`, `--json` adds `updated` and `kept_previous`
to each package, `updated` to the summary, and the top-level `reminder` only when
a record was written. Without `--update`, the JSON object is unchanged.

A `github-release` check reads the GitHub releases API. Set `GITHUB_TOKEN` to
raise the rate limit; Modn sends it only to `api.github.com`. A `nexus` check
reads the Nexus file list and needs an API key from `modn auth nexus set`, from
the OS credential store or from `MODN_NEXUS_API_KEY`; a missing key is an
`error` for that package. Give `<mod-id>` or `<game-id>/<mod-id>` to check one
package; an ID that exists in several games needs the qualified form.

`sign` and `verify` ignore a root `.git` entry, so both run in a Git checkout.
Under `--json` a failure carries the `BUCKET_FAILED` error code.

## Module releases and trust

A game module release is a required `version` plus the BLAKE3 digest of
`module.json` and its entrypoint. The registry keeps retained releases and one
active release under `<data>/game-modules/<game-id>/`. See
[game modules](game-modules.md#module-releases).

```sh
modn bucket trust-modules <bucket> [--fingerprint <KEY_ID>] --yes
modn bucket untrust-modules <bucket>
modn module list [--json]
modn module pin <game-id>
modn module unpin <game-id>
modn module update <game-id>
modn module rollback <game-id> [--to <version>]
```

`bucket trust-modules <bucket>` trusts the modules of one registered signed Git
catalog. It prints the pinned signer key ID and refuses without `--yes`.
`--fingerprint <KEY_ID>` is optional and must match that key ID. Trust covers the
whole bucket. A signer key change ends trust.

`bucket untrust-modules <bucket>` removes the trust record and keeps the bucket
registered. Retained modules from that bucket are then refused at use.

`module list` verifies and lists every retained release. Each entry has the
module identity, `blake3`, `source`, `active`, `source_trusted` and `pinned`.
Text output marks an active release `[active]` and the pinned release `[pinned]`.
It also warns when the release is not a trusted module source: its recorded
signer must be authorized by the signer the bucket's trust record currently
names, and `main` is always trusted.

`module pin <game-id>` records the active version and digest in `pin.json`.
While pinned, automatic imports, `module update` and `module rollback` do not
move the active release. `module unpin` removes the pin.

`module update <game-id>` fetches the module's source bucket and switches to a
newer retained release. Under `--json` it reports `game_id`, `from`, `to` and
`outcome`. The outcomes are `imported`, `unchanged`, `not_newer` and `pinned`.
A local registration has no source bucket, so update refuses it.

`module rollback <game-id>` switches the active release to the previous retained
release. `--to <version>` selects a specific retained release. Rollback changes
only future plans; it never changes installed files or game files. It refuses
while the module is pinned.

`bucket sync <name>` reports the modules it found. Text output prints each
imported release and each ignored module. It also prints `sequence <N> accepted`
for a numbered catalog and the expiry warning when the signed expiry passed; both
exit 0. A lower or dropped number is refused with `CATALOG_ROLLBACK`, and a reuse
of an accepted number with another digest with `CATALOG_SEQUENCE_CONFLICT`. Both
refusals change nothing on disk. `--json` adds `sequence` when the catalog is
numbered and `warnings` when a warning was raised, and keeps the existing keys.
`--json` adds a `modules` value with two arrays:

- `imported`: each entry has `game_id`, `version`, `blake3` and `outcome`.
- `ignored`: each entry has `game_id` and `reason`, either `untrusted_source` or
  `official_priority`.

The reason `untrusted_source` means Modn did not parse or execute the module.
Run `bucket trust-modules` to import it. The reason `official_priority` means
`main` provides the game, so Modn uses the official module. `doctor` reports
that case as `MODULE_HIDDEN_BY_OFFICIAL`.

## Game detection

`modn game detect` reads the Steam, GOG and Epic libraries on Windows. It
matches each listed folder against the store identities that game modules
declare, and the module confirms the folder. See
[game-modules.md](game-modules.md#store-identities-and-detection).

```sh
modn game detect --json
modn game detect --register --json
modn --game cyberpunk-2077 game detect --json
```

Without `--register`, detection writes nothing, not even an empty state
database. `--register` registers each new confirmed installation with the
store as its `source`. It writes manager state only, never game files. An
installation that is already registered keeps its registration and is reported
again. Global `--game` limits detection to one game; otherwise Modn checks every
official module and every registered third-party module. `--state-dir` selects
the profile whose registrations are read and written.

`--json` prints one object:

```json
{"installations":[{"game_id":"cyberpunk-2077","store":"steam","store_id":"1091500",
  "path":"C:\\...\\Cyberpunk 2077","status":"new"}],
 "refused":[{"game_id":"balatro","store":"steam","store_id":"2379780",
  "path":"C:\\...\\Balatro",
  "reason":"DETECT_FOLDER_UNCONFIRMED: the folder does not contain Balatro.exe"}],
 "skipped":[]}
```

`status` is `new`, `registered` (by this run) or `already_registered`.
`refused` lists folders that matched a store identity but that the module did
not confirm. `skipped` lists games whose module could not be read. One
unreadable registered module is reported in `skipped` and does not stop
detection of the other games.

`modn game add <game-id>` without `--path` uses the same detection for one
game. It registers the installation only when exactly one is confirmed.

## Launching a game

`modn play <game-id>` starts one registered installation. Use `--path` when
several installations are registered for the same game. An unregistered folder
is refused with `LAUNCH_INSTALLATION_UNREGISTERED`; register it with
`modn game add` first.

```sh
modn play cyberpunk-2077 --json
modn play balatro --path "C:\\...\\Balatro"
```

Play is read-only: it writes no manager state and no game files. It chooses the
store URI when detection shows that the store installed the selected folder.
Otherwise it starts the module's declared executable with the game folder as its
working directory. A game module declares both as data; see
[game-modules.md](game-modules.md#launch-targets). Play holds the transaction
lock from its pending-transaction check until the process starts or the URI
opens, so a concurrent install or uninstall cannot begin in between. The lock is
released before the game runs.

`--json` reports what was launched:

```json
{"game_id":"cyberpunk-2077","installation":"C:\\...\\Cyberpunk 2077",
 "target":{"kind":"store_uri","store":"steam","uri":"steam://rungameid/1091500"},
 "warnings":[]}
```

Play refuses while a transaction awaits recovery with
`LAUNCH_RECOVERY_PENDING`; run `modn recover` first. It refuses an unusable or
unsafe target with `LAUNCH_TARGET_UNAVAILABLE` or `LAUNCH_TARGET_UNSAFE`. When
manager-owned files are missing or changed outside Modn, it warns with
`LAUNCH_MANAGED_FILES_CHANGED` and still launches. Run `modn doctor` to inspect
the changed files.

## Deploy

`modn deploy <game>` runs the deploy tool that the selected game module
declares, and records what it wrote. See
[game modules](game-modules.md#deploy-tools) for the `deploy` manifest object.

```sh
modn deploy cyberpunk-2077 --dry-run --json --path "<game>"
modn deploy cyberpunk-2077 --yes
modn deploy cyberpunk-2077 --timeout 120 --yes
```

| Flag | Rule |
|---|---|
| `<game>` | The game ID whose module declares a deploy tool. Global `--game` must equal it. |
| `--path <DIR>` | Selects one registered installation when several are registered for the game. |
| `--yes` | Confirms running the external tool and writing game outputs. Without it the command prints the plan and exits nonzero. |
| `--dry-run` | Prints the same plan and changes nothing. It conflicts with `--yes`. |
| `--timeout <SECONDS>` | Lowers the module's declared deadline. It must be at least 1 and never above the declared value. |

The command holds the transaction lock for the whole run, so a concurrent
install or uninstall cannot change the tool's input files. It refuses while a
transaction is pending with `PENDING_TRANSACTION`. [transactions.md](transactions.md#deploy-transactions)
describes the snapshot, the confinement of the process tree, the timeout and
the restore on failure.

`--dry-run` is read-only: it resolves the tool, validates it, measures the
declared outputs and writes no game file, manager record or snapshot. The plan
names the tool, its arguments, the outputs, the current size of each output and
the effective timeout.

A real run prints the tool, its arguments, the outputs, the snapshot size, the
tool exit status and the count of created, replaced and deleted files. A
non-empty stderr tail follows on stderr. Under `--json` a real run prints one
object:

```json
{"game_id":"cyberpunk-2077","installation":"C:\\...\\Cyberpunk 2077",
 "tool":"tools/redmod/bin/redMod.exe","args":["deploy"],
 "outputs":["mods","r6/cache/modded"],"dry_run":false,
 "operation_id":"deploy-3f9c1a","snapshot":{"id":"deploy-3f9c1a","files":412,"bytes":40058880},
 "exit":{"code":0,"truncated":false},"duration_ms":12400,
 "changed":[{"root":"game","path":"mods/foo/info.json","action":"created",
             "blake3_before":null,"blake3_after":"…","bytes_after":812}]}
```

`action` is `created`, `replaced` or `deleted`. `blake3_before` is null for a
created file and `blake3_after` is null for a deleted file. `exit.code` is null
when the tool ended by a signal, and `exit.truncated` reports a stream longer
than the kept 64 KiB tail. `--dry-run --json` prints the plan instead, with
`"dry_run": true`, `existing`, `"changed": []`, no `operation_id` and no
`snapshot`.

A module with no `deploy` object is refused with `DEPLOY_UNSUPPORTED`. An
invalid declaration is `DEPLOY_MODULE_INVALID`; an unsafe tool or output is
`DEPLOY_TOOL_UNSAFE` or `DEPLOY_OUTPUT_UNSAFE`; a tool failure, timeout or
unprepared run is `DEPLOY_FAILED`; an unconfirmed process tree is
`DEPLOY_PROCESS_TREE_NOT_STOPPED`. A cancellation before the commit point is
`CANCELLED`. The default code is `DEPLOY_FAILED`; `--game` that differs from
the positional game is also `DEPLOY_FAILED`. A run without `--yes` exits
nonzero with `INVALID_ARGUMENTS`, or with `APPROVAL_REQUIRED` when
`--progress json` is enabled, because progress mode never prompts.

Modn does not run the tool again after an install, update or uninstall. Run
`modn deploy` again when the installed inputs change. `modn undo` restores a
deploy from its snapshot without running the tool; see
[history.md](history.md#undo).

## Themes

`modn theme` validates, registers and selects desktop themes. A theme lives in
a bucket at `themes/<game-id>/<theme-id>/`. See
[Game themes](themes.md) for the folder layout, the CSS contract and the
selection order. The group has seven commands: `check`, `register`, `list`,
`remove`, `select`, `reset` and `resolve`. Every command accepts `--json` and
exits 0 on success. The global `--game` flag selects a game for `list`, `remove`
and `resolve`.

- `modn theme check <directory>` validates a theme directory. It writes `ok`,
  `theme` and `diagnostics`. The exit status is 0 when `ok` is true, and
  non-zero otherwise.
- `modn theme register <directory>` validates, copies and registers a local
  theme. It writes `registered` and `digest`. It has no `--trust` flag. A
  refused theme copies nothing and exits with status 1 in `--json` mode. It
  prints this envelope on stderr:
  `{"error":"THEME_INVALID","message":"<text>","diagnostics":[<diagnostic object>...]}`.
- `modn theme list [--game <game-id>]` lists registered and bucket themes. It
  writes `themes` and `diagnostics`. A none selection marks no theme selected.
- `modn theme remove <theme-id> [--game <game-id>]` removes one registration.
  It writes `removed`. `--game` is required when the id exists for several
  games.
- `modn theme select <game-id> <theme-id> [--variant <variant>]` stores a theme
  selection. `modn theme select <game-id> --none` stores the explicit none
  choice, which keeps the default theme even when the game has an official
  theme. `--none` conflicts with a theme id and with `--variant`; a bare
  `select <game-id>` is a usage error. It writes `selected`.
- `modn theme reset [--game <game-id>]` clears one game or every game. It
  clears a theme selection and the none choice, so the official theme applies
  again. It writes `reset`.
- `modn theme resolve --game <game-id>` returns the theme that the desktop
  must apply. It writes `game`, `theme`, `fallback` and `diagnostics`.
  `theme: null` means the default theme, including after a none selection;
  then `fallback` is null and the official theme is not used.

## Games, packages and uninstall

`modn game remove <game-id>` only unregisters an installation and never
deletes game files. It refuses to orphan managed mods or pending transactions;
use `--path` if multiple installations have the same ID. `modn list`
shows manager-owned packages, not unmanaged content. `modn uninstall`
accepts the managed-package ID shown by `modn list`, or the catalog name the
package was installed under: `mod`, `game/mod` or `bucket/game/mod`. `modn list`
shows that name beside each ID. A name that matches several packages is refused.
Packages from a standalone archive have no catalog name, only an ID.
A package installed directly from an `nxm://` link carries a `nexus` object in
`list --json` with its game domain, mod and file IDs, file name, and upstream
name and version when known.
Plain and catalog packages have no `nexus` field.
The record stores no API key, nxm grant value or download URL.

A package's `directories` are its exclusive folders, which it owns entirely.
Modn also records each folder it creates for owned files, such as
`red4ext/plugins`. These folders belong to the game installation, not to one
package. An uninstall removes each one when it is empty and keeps it while
other content, such as a runtime log, remains. `modn list` prints these
folders after the packages, and `doctor --json` reports them as
`created_directories`. `list --json` stays an array of packages.

`modn uninstall <package> --dry-run` lists the packages it would remove, in
order, and writes nothing. `--include-deps` also removes each dependency that
no remaining package needs. `--cascade` also removes every package that needs
the selected one, dependents first. Without `--cascade`, a needed package is
refused. Modn does not record whether you asked for a package or it came in as
a dependency, so `--include-deps` also removes a dependency you installed on
its own, once nothing else needs it. Review the dry run first. `--yes` and
`--dry-run` exclude each other. Each package is a separate recoverable
removal under one lock. If one fails, the earlier removals stay done, the rest
stay installed, and the error names both.

## modn profile

`modn profile` manages named profiles for one game installation. Registering an
installation creates an active `default` profile. An install also creates it
when it is missing. Exactly one profile is active, and its priority order
decides the files on disk. Installs join the active profile at the next
priority. See [profiles.md](profiles.md).

```sh
modn profile list [--path DIR]
modn profile create <name> [--clone <name>] [--path DIR]
modn profile delete <name> --yes [--path DIR]
modn profile priority <package> (--before <package> | --after <package> | --rank N) \
  [--profile NAME] [--apply] [--dry-run] [--yes] [--path DIR]
modn profile enable <package> [--profile NAME] [--dry-run] [--yes] [--path DIR]
modn profile disable <package> [--profile NAME] [--dry-run] [--yes] [--path DIR]
modn profile switch <name> [--dry-run] [--yes] [--path DIR]
modn profile apply [--profile NAME] [--dry-run] [--yes] [--path DIR]
```

Every subcommand accepts the global `--json` flag. `profile switch` also
accepts `--progress json`. A successful command exits 0; a refusal exits 1 and
`--json` names its code.

- `profile list` prints every profile, the active marker and the packages in
  rank order. JSON has `game`, `path` and `profiles`. Each profile has `name`,
  `active`, `created_at` and `packages`. Each package has `package`, `rank`,
  `priority`, `enabled` and `shadowed_files`.
- `profile create` makes an inactive profile. `--clone` copies memberships,
  priorities and enabled flags. JSON is one profile object. A duplicate name is
  `PROFILE_EXISTS`; an unknown clone source is `PROFILE_NOT_FOUND`.
- `profile delete` needs `--yes` (`APPROVAL_REQUIRED`). It deletes an inactive
  profile, its memberships and any package that no other profile contains. It
  changes no game files. The active profile is `PROFILE_ACTIVE`; the only
  profile is `PROFILE_LAST`. The active check comes first, so the only profile
  normally reports `PROFILE_ACTIVE`. JSON is `{"deleted":"<name>"}`.
- `profile priority` places one package with exactly one of `--before`,
  `--after` or `--rank`. Rank 1 is the winner. Without `--apply` it changes
  ranks only. `--apply` also writes the winners and needs `--yes` when files
  change. On an inactive profile, `--apply` changes the ranks and then fails
  with `PROFILE_FAILED`. `--dry-run` writes nothing. JSON has `profile`,
  `package`, `rank`, `applied`, `changes` and `dry_run`. Each change has
  `path`, `action`, `from` and `to`.
- `profile enable` and `profile disable` change one membership. On the active
  profile the files follow; a file change needs `--yes`. On an inactive profile
  only the flag changes. `--dry-run` writes nothing. JSON has `profile`,
  `package`, `enabled`, `active`, `changes` and `dry_run`. A missing package is
  `PACKAGE_NOT_FOUND`.
- `profile switch` activates another profile. `--dry-run` prints the plan and
  writes nothing; JSON has `game`, `path`, `from`, `to`, `remove`, `write`,
  `unchanged`, `unchanged_paths`, `entering`, `leaving`, `bytes_to_write` and
  `dry_run: true`. A real run needs `--yes` and reports `removed`, `written`,
  `unchanged`, `entering`, `leaving` and `operation_id`. Refusals come in this
  order: `PENDING_TRANSACTION`, `PROFILE_NOT_FOUND`, `PROFILE_ACTIVE`,
  `PROFILE_DRIFT`, `PROFILE_ARCHIVE_MISSING`, then `CONFLICT` for an unmanaged
  file. With `--progress json`, a stdin `cancel` before the commit point reports
  `CANCELLED` and changes nothing. `modn undo` of a switch is `UNDO_CONFLICT`.
- `profile apply` writes the priority winners of the active profile. An
  inactive profile is `PROFILE_FAILED`, also with `--dry-run`. JSON has
  `profile`, `changes` and `dry_run`.

`modn list` prints `Profile: <name>`, a `#N` marker for each enabled member, and
`disabled` for a disabled member. `modn list --json` stays one array and adds
`profile`, `rank`, `enabled`, `shadowed_files` and `priority` to each package.
`rank` is null for a disabled package. `modn doctor` prints one profile line
and each issue. Its `profile` object has `name`, `active`, `packages`,
`overlapping_files`, `consistent` and `issues`. Each issue has `kind`, `path`,
`package`, `detail` and `advice`. The kinds are `winner_mismatch`,
`shadowed_claim_unrecoverable` and `other_profile_archive_missing`. Doctor never
repairs. See [inventory.md](inventory.md#profile-health).

## modn conflicts

`modn conflicts [--profile NAME] [--path DIR]` lists each path that two or more
enabled packages of the profile claim. It is read-only, and it exits 0 when no
path overlaps. Claims appear in priority order, and the winner is marked. The
default profile is the active one. An unknown profile is `PROFILE_NOT_FOUND`;
state errors use `CONFLICTS_FAILED`.

`--json` prints `game`, `path`, `profile`, `active` and `conflicts`. Each
conflict has `root`, `path`, `winner`, `consistent` and `claims`. Each claim has
`package`, `rank`, `priority`, `winner`, `blake3` and `bytes`. An inactive
profile has a null `winner` and `consistent: true`. For the active profile,
`consistent: false` means the stored winner is not the priority winner; run
`modn profile apply --yes`. See
[profiles.md](profiles.md#conflict-priority).

## Operation history

`modn history` lists committed install, update, uninstall, profile switch and
deploy operations, newest first. `--json` prints one array; the default prints a
short table of ID, kind, game, packages and time. `--game <game-id>` keeps one
game. `--state-dir` selects the manager profile, including its history.

Each record holds the operation ID and kind, game ID, installation root, UTC
time, and for every package the mod ID, package IDs before and after, release
versions and source descriptors, the archive BLAKE3 pin, and the owned files
with content digests before and after. A profile switch record holds only the
files it changed and has no release data. A deploy record has one synthetic
package with the mod ID `deploy` and lists the generated files it changed; the
default output prints `deploy (N files)`. A record is written in the
same SQLite transaction as the ownership change. A cancelled, refused,
dry-run or rolled-back operation writes none. See
[operation history](history.md) for the JSON shape and storage tables.

Each successful `install`, `update`, `uninstall`, `undo`, `deploy` and
`profile switch` under `--json` adds a top-level `operation_id` field to its
result. It names the
history record that the write committed, so a caller can undo exactly that
operation.
The committing write reports the ID, so a concurrent write on the same game
cannot change it. A write that commits several records, such as a
multi-package uninstall or a multi-package update undo, reports the newest
record, which a plain `modn undo` reverses first. The field is absent only
when the write commits no record.

## Undo

`modn undo [<operation-id>] --yes` reverses one committed operation from
`modn history`. Without an ID it selects the newest operation for the selected
installation. `--path <directory>` selects the installation and `--game
<game-id>` selects a registered game; when several installations of one game
are registered, a missing `--path` is refused instead of guessing. An explicit
ID from another installation or game is refused with `UNDO_NOT_FOUND`, and the
message names the installation that owns the record. The inverse follows the
recorded kind: an install is removed, an update installs the earlier release
again, and an uninstall installs the recorded release again. A `deploy` record
restores the before-state in its snapshot and does not run the tool again: a
pruned or unreadable snapshot is `DEPLOY_SNAPSHOT_MISSING`, and an output that
changed outside Modn, or a later operation on a recorded path, is
`UNDO_CONFLICT`. A `profile_switch` record is refused with `UNDO_CONFLICT`;
switch profiles instead. The command writes one new history record whose
`undoes` field names the target. An undo of a deploy is itself a deploy record,
so a plain `modn undo` reverses the undo.

Undo refuses before any change to game files, manager state, ownership or
history when a later operation on the same installation
touched one of the target's packages or files. The error is `UNDO_CONFLICT` and
names that newer operation; undo it first. A package whose recorded source is
`manual` cannot be fetched again: the error is `UNDO_SOURCE_MANUAL`, and you
must place its archive with `modn install --file`. `git` and `nexus` releases
are restored only from the archive cache. When the archive is no longer cached,
the error is `UNDO_FAILED`; reinstall the release from the catalog. A Nexus
download needs a new nxm link. Undo of an update or an uninstall rebuilds the
release from the record's qualified catalog identity and its declared
dependencies, conflicts and native-injector flag. The restored package keeps
the catalog name for `modn update`, blocks uninstalling a package it requires,
and follows the same native-injector policy as an install: the stored approval
or `--allow-native-injector` is required, else the undo refuses with
`NATIVE_INJECTOR_NOT_ALLOWED` before a game write. Executable restores use the
stored approval for `(game path, bucket, mod ID)` plus every explicit
`--allow-executable` path; an undeclared explicit path authorizes the restore
but is not stored as an approval.

Undo also checks every restored file against the record: the archive member
that the current module selects for a destination must have the recorded
`digest_before` BLAKE3 digest, or the error is `UNDO_FAILED` with no change. A
planned file whose root differs from the record is refused the same way.
Restored files are written below their recorded root, including a
module-declared appdata content root. A history record written before the
catalog declarations were stored cannot restore an update or an uninstall: the
error is `UNDO_FAILED` and asks you to install the release again. Normal
refusals stay: a pinned package (`PACKAGE_PINNED`), a package another installed
package needs, an unfinished transaction (`PENDING_TRANSACTION`) or an
ownership `CONFLICT` blocks the undo. A multi-package undo commits every
package or none.

`--dry-run` runs the restore preflight checks of the real undo: source and
archive digest, stored or explicit approvals, the native-injector policy, the
recorded roots and destinations, and the selected archive member digests. It
verifies the archives and prints the inverse. It changes no game file, manager
state, ownership or history, but on a cache miss it can download a release
archive into the archive cache. It starts no transaction, so it does not run the checks that need the live installation (a
pinned package, a package another one needs, an unfinished transaction and an
ownership `CONFLICT`); the real undo can still refuse for those. `--yes` is
required to change game files. `--json` prints one object.
`--progress json` reports phases and accepts `cancel` before the commit point;
a cancellation also stops the archive reads that the checks perform.
The default error code is `UNDO_FAILED`.

## Native-injector and executable approval

Modn stores one approval per bucket, mod and game installation. It records the
release capabilities you approved: whether the release is a native injector,
and the executable payload paths it declares. An approval for one bucket never
covers a mod with the same ID from another bucket, because a different
publisher may ship different native code or executables. An install or update
covered by that approval needs no flag. `modn uninstall` keeps the approval. A
release that drops a capability does not shrink it.

A release that adds a capability the stored approval does not cover is refused
before a game write. A new native injector, including a native-injector
dependency, returns `NATIVE_INJECTOR_NOT_ALLOWED`. A new executable path
returns `APPROVAL_REQUIRED`. The JSON error names the mod ID and the uncovered
capabilities, for example:

```json
{"error":"APPROVAL_REQUIRED","mod_id":"example","package":"main/cyberpunk-2077/example","uncovered":{"native_injector":false,"executables":["engine/tools/new.exe"]},"flags":["--allow-executable"]}
```

Pass the matching flag to approve the release:

```sh
modn install main/cyberpunk-2077/example --allow-native-injector --yes
modn install main/cyberpunk-2077/example --allow-executable engine/tools/new.exe --yes
modn update example --allow-native-injector --yes
```

A successful install or update widens the stored approval. A cancelled,
refused, dry-run or rolled-back operation stores nothing. An interactive prompt
can approve new executable paths. `modn undo` also reads the stored approval
and accepts the same flags for a restored release; it stores nothing after the
restore. An explicit `--allow-executable` path may authorize an archive member
that the manifest does not declare. It is passed to planning and execution but
is not saved in the stored approval, which keeps only declared capabilities.
The flag applies to game-root and content-root destinations alike; for a
content-root operation, name the destination exactly as the preview reports it.
`install --dry-run --json` reports `approval.required`,
`approval.covered_by_stored_approval`, the stored approval and the uncovered
capabilities. There is no command to revoke an approval; `modn uninstall` does
not remove it.

## Nexus Mods credentials and downloads

`modn auth nexus set` reads the API key from the first line of stdin and saves it in the operating system credential store.
The key never appears on the command line.
`modn auth nexus status` reports whether a key is set, and whether it comes from the credential store or `MODN_NEXUS_API_KEY`.
`modn auth nexus clear` removes the stored key.

`modn auth nexus login` signs in with Nexus Mods single sign-on (SSO) instead of a pasted key.
It connects to the Nexus SSO service, prints the approval page and opens it in the default browser.
`--no-browser` only prints the page.
After the user approves the request, Nexus sends the account's API key.
Modn saves the key in the credential store and replaces any stored key; run the command again to get a new key.
The key never appears in output, error messages or `log.txt`.
`--timeout <SECONDS>` sets how long Modn waits for the approval; the default is 300.
`--application <SLUG>` names the application that Nexus Mods registered; the default is `modn`.
Nexus Mods must register that slug before the approval page accepts it.
A refused request fails with `NEXUS_SSO_REJECTED`, a request nobody approves in time fails with `NEXUS_SSO_TIMEOUT`, and a service that Modn cannot reach fails with `NEXUS_SSO_UNAVAILABLE`.
After a dropped connection, Modn reconnects up to three times with the same request.
`MODN_NEXUS_API_KEY` overrides a stored key.

A Premium account needs only the API key for a `nexus` source.
A free account also passes the Nexus "Mod Manager Download" link with `--nxm`:

```sh
modn install main/cyberpunk-2077/example --nxm "nxm://cyberpunk2077/mods/6945/files/123456?key=...&expires=..."
modn update example --nxm "nxm://cyberpunk2077/mods/6945/files/123457?key=...&expires=..."
```

`--nxm` is repeatable on `install` and `update`.
Modn matches each link to a package by game domain, mod ID and file ID.
An unmatched link is an error.

`modn nxm resolve <link>` validates one link and lists the catalog releases whose
Nexus source names the linked file. It reads the local buckets and makes no request.
Each JSON match has `selector` (`bucket/game/mod`), `bucket`, `game`, `mod`,
`version` and `current`. Only a `current` release installs with `modn install`.
The output names the game domain, mod ID and file ID, but never the key or the expiry.
A malformed, expired or unsupported link fails with `INVALID_ARGUMENTS`.
The JSON also has a top-level `game`. It names the one game whose module
declares the link's domain as its `nexus_domain`, or the one game every
match belongs to. It is `null` when neither names a game.
A link that no catalog release names still resolves. It reports
`matches: []` with that `game`, and exits 0.
The link expires quickly and may remain in shell history.
The desktop app opens clicked links; see [desktop.md](desktop.md#nexus-links).
See [sources.md](sources.md) for transport and secrecy guarantees.

`modn install <nxm://...>` installs one Nexus file directly. No catalog
release needs to pin it:

```sh
modn install "nxm://cyberpunk2077/mods/6945/files/123456?key=...&expires=..." --dry-run --download --json
modn install "nxm://cyberpunk2077/mods/6945/files/123456?key=...&expires=..." --yes --review <review_identity>
modn install "nxm://cyberpunk2077/mods/6945/files/123456" --fomod --yes
```

The game comes from the one module that declares the link's domain as its
`nexus_domain`. Pass `--game <game-id>` when no module declares it, or
when several do. Modn refuses a `--game` whose module declares a different
domain. A Premium link may omit the `key` and `expires` query. A free
account passes the grant that the link carries.

`--dry-run` without `--download` makes no network request. It refuses
with `INVALID_ARGUMENTS`, because the archive name and bytes stay unknown
offline. `--dry-run --download` fetches the file metadata and the archive
into the verified cache. It plans the archive through the game module.
With `--fomod`, it plans the archive through its FOMOD installer. The
output is the standard plan document with `review_identity`, plus
`fomod_choices` under `--fomod`. `--download` with `--yes` is accepted and
changes nothing.

A commit needs `--yes`. Pass `--review <review_identity>` to pin the
reviewed plan; a changed plan fails with `PLAN_STALE`. The package records
its Nexus provenance in `state.sqlite`. `modn list --json` shows it as the
`nexus` object. Uninstall and `modn undo` remove it with the package.
`--file` and `--nxm` refuse a direct target. The cataloged form
`modn install <selector> --nxm <link>` is unchanged.

## Collections

`modn collection list` lists the collections of every bucket. `--game` limits
the list to one game. Each JSON entry has `bucket`, `game`, `id`, `name`,
`summary`, `mods` and `suggested`. `suggested` is true only for a `main`
collection that sets `suggest_on_first_install`.

`modn collection show <collection>` accepts `collection`, `game/collection` or
`bucket/game/collection`. Its JSON lists the current release of each mod under
`mods` (`id`, `name`, `version`, `native_injector`) and the IDs that the bucket
does not publish under `missing`. An unknown collection is
`COLLECTION_NOT_FOUND`, and a name that matches several is `AMBIGUOUS_TARGET`.

`modn collection install <collection>` installs the collection mods that the
selected installation does not hold, with their dependencies, as one stack. The
stack is one transaction and one history operation, so one `modn undo` removes
it. It takes the flags of `modn install`, except `--review`. A mod that is
already installed is skipped. When every mod is installed, the command fails
with `ALREADY_INSTALLED`. When the bucket does not publish a mod of the
collection, the command fails with `MOD_NOT_FOUND` and changes nothing. Each
`--file` archive must match a release that the stack installs.
`--skip <mod>` leaves one collection mod out; repeat it for more mods. A
`--skip` that names no mod of the collection fails with `MOD_NOT_FOUND`.

`modn --game <game> collection suggest` prints `{"suggestion": ...}` under
`--json`. The value is the `main` collection that sets
`suggest_on_first_install` for the game, with an `installed` flag on each mod.
The value is `null` when no such collection exists, when the installation
already holds a managed package, or when Modn remembers an answer for the game.
`modn collection install` of a suggested collection remembers the answer
`installed`. `modn collection decline <collection>` remembers the answer
`declined`; it fails with `COLLECTION_NOT_FOUND` for a collection that Modn
does not suggest. The answers live in `collection-answers.json` in the manager
profile.

## Packs

A pack lockfile records the catalog packages of one installation. Each entry
has the bucket, mod ID, exact version and archive BLAKE3 pin.

```text
modn --game test-game pack export --output setup.pack.json
modn pack import setup.pack.json --file ./base.zip --file ./loader.zip --yes
```

`modn pack export` writes the pack to `--output`, or to standard output.
Under `--json` it prints `{"pack", "output", "left_out"}`.
`left_out` names the managed packages without a catalog release, such as a
standalone archive. The pack does not include them.

`modn pack import <file>` takes the install options of `modn install`. Without
`--yes` it shows the plan and asks before it changes files; `--dry-run` only
shows the plan. The import installs every package that is not installed yet as
one stack: one transaction, newest-first rollback and one undo. A failed
import leaves the previous state. Each archive comes from the sources of its
bucket release, and a Nexus source uses your own Nexus access.

Modn treats a pack as untrusted input:

- It reads at most 1 MiB and refuses an unknown field or schema version.
- It refuses a mod that no bucket publishes at the pinned version, with
  `MOD_NOT_FOUND`.
- It refuses a pin that differs from the bucket's pin, with
  `DIGEST_MISMATCH`. For a release without a bucket pin, the archive must
  match the pack pin.
- It refuses `ALREADY_INSTALLED` when every package is installed.

### Publish a pack on GitHub

```text
GITHUB_TOKEN=... modn --game test-game pack publish --github owner/repo --tag v1 --key ./keys/author.key
modn pack import github:owner/repo@v1 --yes
```

`modn pack publish` signs a pack of the selected installation with a minisign
key from `modn catalog keygen`. It creates the GitHub release `--tag` in
`--github` and uploads `pack.json`, `pack.json.minisig`, `pack.pub` and the
archives. `--password-env` names the variable that holds the password of an
encrypted key. The token comes from `GITHUB_TOKEN` and must be able to create
releases.

By default the release uploads the archive of every package. Modn takes each
archive from a `--file` that matches its BLAKE3 pin, or from the download
cache. `--reference-origins` uploads only the packages that have no download
source; the others keep their bucket source. The pack records the origin of
each uploaded archive: the catalog package, its download URL and its authors.

You are responsible for the right to redistribute what you upload. Modn does
not check licences. Before the first upload to a repository, Modn asks you to
confirm that right and records your answer. Without a terminal, pass `--yes`.
Under `--json` publish prints `{"reference", "signer", "packages", "uploaded",
"left_out"}`.

`modn pack import github:<owner>/<repo>@<tag>` reads the public release
without a token. It verifies the signature of `pack.json` with `pack.pub` and
then applies trust on first use: the first import from a repository records
its signer in the profile file `pack-trust.json`. A later import from that
repository refuses a different signer. A bad signature or a changed signer is
refused with `PACK_SIGNATURE_INVALID` before Modn reads the pack. An unsigned
release is refused with `PACK_SIGNATURE_INVALID` unless you pass
`--allow-unsigned`. The uploaded archives install through the same pins and
transaction as a local pack.

### Share a pack from your PC

```text
modn --game test-game pack share --key ./keys/author.key
modn pack import blobaa...  --yes
```

`modn pack share` serves a pack of the selected installation directly from
your PC over [iroh](https://www.iroh.computer/), and prints a ticket. It takes
the content options of `modn pack publish`: `--file`, `--reference-origins`,
`--include-module` and `--yes`. `--key` and `--password-env` sign the pack;
without `--key` the pack is unsigned. The command serves until you press
Ctrl-C.

**Your PC must stay online, with `modn pack share` running, until every peer
finishes the download.** Modn stores no copy on a server.

`modn pack import <ticket>` downloads the pack and its archives from the
sharing PC and installs them as for a `github:` import. The same signature and
trust-on-first-use checks apply. The trust store keys the signer by
`iroh:<endpoint-id>`, the sharing PC's endpoint ID.

- The BLAKE3 pin of each archive is its iroh-blobs hash. Before Modn downloads
  an archive, it compares the hash that the sharing PC serves with the pin in
  the pack, and refuses a difference with `DIGEST_MISMATCH`. Modn never takes
  a pin from the ticket. iroh-blobs verifies the bytes while they stream.
- Before a transfer, Modn asks the sharing PC for the BLAKE3-verified size of
  the file. It refuses an archive over the pack limit, and a share index or
  collection over 1 MiB, without downloading it. Cancelling a `--progress
  json` operation or pressing Ctrl-C stops a connect or a transfer, and one
  asset may take at most 30 minutes.
- Modn creates the endpoint secret key `peer-secret.key` in the profile folder
  without overwriting an existing key, and readable only by you on Unix. The
  key keeps the endpoint ID the same after a restart. Your answer to the
  redistribution question applies to that endpoint ID.
- A ticket carries the endpoint ID and the relay URL, never direct addresses.
  The importer finds direct addresses through discovery, and falls back to the
  relay. A relay forwards encrypted traffic and stores no data.
- `--relay <url>` on `share` and on `import` replaces the default n0 relays.
  Repeat it for more relays.

Under `--json` share prints one line `{"ticket", "endpoint", "signer",
"packages", "shared", "left_out"}` before it starts to serve.

### Seed archives

`modn seed <mod>` keeps a redistributable archive available to peers, and
`modn serve` serves the seeded archives. Seeding is off by default. See
[seeding.md](seeding.md) for what peers can see, the settings and how to run
the server as a service.

### Game modules in a pack

`modn pack publish --include-module` also uploads the active module release
of the game as `module.json` and `module-<entrypoint>`. The pack pins the
module version, its BLAKE3 digest and its entrypoint in the `module` field.
Publish refuses a game that `main` supplies, because the official module
always wins.

On import, Modn reads a pack module only from a signed `github:` release or a
signed share. A
local pack file that names a module is refused with `INVALID_ARGUMENTS`. An
unsigned release with a module is refused with `PACK_SIGNATURE_INVALID`, also
with `--allow-unsigned`. Then:

- When `main` supplies the game, Modn prints a note, keeps the official
  module and installs the packages.
- Modn checks the module files against the pack pin and the `module.json`
  identity, with `DIGEST_MISMATCH` on a difference.
- A module runs publisher code, so the import needs `--trust-modules`.
  Without it the import is refused with `APPROVAL_REQUIRED` and changes
  nothing.
- The module enters the registry with the rules of
  [module releases](#module-releases-and-trust): a newer release becomes
  active, a pinned module keeps its release and an older one is retained.
  The release records the pack signer and counts as a local registration, so
  `module update` does not apply to it.
- When the package install fails or you decline it, Modn restores the module
  release that was active before, or removes the new one.
- `--dry-run` reports the module without importing it.

Current limits: a pack names packages of one bucket and at most one game
module, and it carries no config files.

## Catalog media

`modn media <mod>` downloads the images that a package manifest pins in `media`.
`--index <n>` downloads only the entry at position `n`, counted from 0.
Modn checks each file against its declared size and BLAKE3 pin.
Modn accepts only PNG, JPEG, WebP and GIF images, read from the file signature.
A verified file is stored at `<cache>/media/<blake3>`.
A later call returns the cached file without a download.
Modn never fetches media while it reads, refreshes or installs a catalog.

The JSON output lists each file with `index`, `url`, `blake3`, `size`, `type` (the MIME type) and `path`.
A source failure is `DOWNLOAD_FAILED`.
A wrong size or an unsupported format is `MEDIA_INVALID`.
A pin mismatch is `DIGEST_MISMATCH`.
After a refusal, no unverified bytes stay in the cache.

## Diagnostics log

Each failed command appends one line to `log.txt` in the manager profile: the
directory that `--state-dir` selects, or the default profile. `modn doctor`
prints the path as `Diagnostics log: <path>`, and `doctor --json` reports it
as `log`. The desktop app writes to the same file.

Each line is one JSON object:

```json
{"time":"2026-11-28T14:00:00Z","source":"cli","code":"PLAN_STALE","operation":"install","details":"..."}
```

- `time` is UTC in RFC 3339 form.
- `source` is `cli` or `desktop`.
- `code` is the stable error code from the table below.
- `operation` is the top-level command, such as `install` or `game`.
- `details` holds the full error chain, at most 16 KiB.

Modn redacts the value after `key`, `apikey`, `api_key`, `token`, `password`,
`secret` and `authorization` when an `=` or `:` follows the name. It also
redacts a quoted value, a JSON field and the token after a `Bearer` or `Basic`
scheme, so an authorization header keeps no secret. The log is
limited to 1 MiB. When an entry would pass the limit, Modn renames `log.txt`
to `log.1.txt`, shifts older files up to `log.3.txt` and deletes the oldest.
Modn writes no log when the profile does not exist yet, so a failed command
creates no manager state. Modn never writes the log through a linked profile
or a linked log file. A failure to write the log prints a warning and
does not change the exit status.

## Error codes

Under `--json`, every failure prints one object to stderr:
`{"error":"<CODE>","message":"<text>"}`. The code is stable and
SCREAMING_SNAKE_CASE. A specific code names a condition a caller can act on;
otherwise the command's default code is used. No command reports a generic
`ERROR` code.

| Code | Meaning |
|---|---|
| `ALREADY_INSTALLED` | The installation already holds that archive or release, or the update target already uses the selected archive. |
| `AMBIGUOUS_TARGET` | A mod name matches several catalog mods. |
| `APPROVAL_REQUIRED` | A write needs `--yes` or an interactive confirmation, or a release adds an executable path the stored approval does not cover. |
| `ARCHIVE_INVALID` | An archive cannot be read or changed during the operation. |
| `ARCHIVE_REQUIRED` | A mod has no downloadable source and needs `--file`. |
| `BUCKET_FINGERPRINT_MISMATCH` | A known bucket's `catalog.pub` key ID differs from the fingerprint in the official main list. |
| `CANCELLED` | The operation was cancelled before its commit point by a `cancel` line or an interrupt. |
| `CATALOG_RECORD_INVALID` | A DHT record of a followed catalog key is malformed, expired, dated in the future or signed by another key. |
| `CATALOG_ROLLBACK` | A signed catalog, relocation or key statement goes back to an older or dropped sequence number. |
| `CATALOG_SEQUENCE_CONFLICT` | A signed catalog reuses an accepted sequence number with a different digest. |
| `CATALOG_UNREACHABLE` | No host of a catalog answered, and no DHT record moved it to a host that answered. The previous registration and catalog are kept. |
| `COLLECTION_NOT_FOUND` | No catalog collection matches the target. |
| `CONFLICT` | A declared or ownership conflict blocks the operation. |
| `DEPENDENCY_MISSING` | A dependency is not installed or not intact. |
| `DEPLOY_FAILED` | Default code of `modn deploy`; the tool exited non-zero, timed out, or the run could not be prepared. |
| `DEPLOY_MODULE_INVALID` | The module declares an invalid `deploy` object. |
| `DEPLOY_OUTPUT_UNSAFE` | A declared deploy output is unsafe, or the tool changed a path outside the declared outputs or through a link. |
| `DEPLOY_PROCESS_TREE_NOT_STOPPED` | A deploy process tree could not be confined or confirmed stopped. |
| `DEPLOY_SNAPSHOT_MISSING` | The snapshot a deploy undo needs was pruned or is unreadable. |
| `DEPLOY_TOOL_UNSAFE` | The declared deploy tool is missing, not a regular file, a link, outside the installation, or not `.exe`. |
| `DEPLOY_UNSUPPORTED` | The selected module declares no `deploy` object. |
| `DETECT_FOLDER_UNCONFIRMED` | The game module did not confirm a folder that matched its store identity. |
| `DETECT_FOLDER_UNREADABLE` | A detected game folder cannot be accessed. |
| `DETECT_MODULE_FAILED` | The game module failed while confirming a folder. |
| `DETECT_MODULE_UNREADABLE` | The game module of a requested game cannot be read. |
| `DIGEST_MISMATCH` | A downloaded or supplied archive does not match its pinned digest. |
| `DOWNLOAD_FAILED` | A download did not complete. |
| `GAME_MODULE_ERROR` | A game module failed to load or run. |
| `GAME_NOT_SELECTED` | Modn cannot select one registered game installation. |
| `GIT_PROCESS_TREE_NOT_STOPPED` | A Git process tree could not be confined or confirmed stopped; acquisition ended. |
| `GIT_SOURCE_COMMIT_MISMATCH` | A Git source resolved to another commit. |
| `GIT_SOURCE_FETCH_FAILED` | A Git source could not be fetched or read. |
| `GIT_SOURCE_UNSUPPORTED_ENTRY` | A Git source contains an entry Modn does not install. |
| `HISTORY_FAILED` | Default code of `modn history`. |
| `INVALID_ARGUMENTS` | The command line is invalid. |
| `IO_ERROR` | A filesystem operation failed. |
| `LAUNCH_DRIFT_CHECK_FAILED` | Manager-owned file drift cannot be checked before launch. |
| `LAUNCH_GAME_MISMATCH` | `--game` does not match the game `modn play` selects. |
| `LAUNCH_INSTALLATION_INVALID` | The selected play installation cannot be resolved. |
| `LAUNCH_INSTALLATION_UNREGISTERED` | The selected play installation is not registered. |
| `LAUNCH_MANAGED_FILES_CHANGED` | Manager-owned files changed since Modn installed them. |
| `LAUNCH_RECOVERY_PENDING` | An unfinished transaction must be recovered before launch. |
| `LAUNCH_START_FAILED` | The game process or store URI cannot be started. |
| `LAUNCH_TARGET_UNAVAILABLE` | The game module declares no launch target for this installation. |
| `LAUNCH_TARGET_UNSAFE` | A launch target is missing, is not a file, or resolves outside the game. |
| `MEDIA_INVALID` | A media file has the wrong size or is not a PNG, JPEG, WebP or GIF image. |
| `MOD_NOT_FOUND` | No catalog mod matches the target. |
| `MODULE_LAUNCH_TARGET_INVALID` | A module declares an invalid launch target. |
| `MODULE_NEXUS_DOMAIN_INVALID` | A module declares a Nexus Mods game domain that is not valid. |
| `MODULE_STORE_ID_INVALID` | A module declares a store identity that is not valid. |
| `NATIVE_INJECTOR_NOT_ALLOWED` | A native-injector package needs `--allow-native-injector`, or its stored approval does not cover native code. |
| `NEXUS_SSO_REJECTED` | Nexus Mods refused the SSO sign-in or reported an error. |
| `NEXUS_SSO_TIMEOUT` | The Nexus Mods SSO sign-in did not finish in time. |
| `NEXUS_SSO_UNAVAILABLE` | Modn cannot reach the Nexus Mods SSO service. |
| `NOT_REDISTRIBUTABLE` | `modn seed` refused a release whose record does not set `redistributable: true`. |
| `PACKAGE_NEEDED` | Another installed package needs the selected package. |
| `PACKAGE_NOT_FOUND` | No managed package matches the selector. |
| `PACKAGE_PINNED` | The managed package is pinned. |
| `PACK_SIGNATURE_INVALID` | A published pack is unsigned, badly signed or signed by a new key. |
| `PENDING_TRANSACTION` | An interrupted transaction must be recovered first. |
| `PLAN_BLOCKED` | The installation plan has blockers. |
| `PLAN_STALE` | The plan changed since it was made; run the command again. |
| `PROFILE_ACTIVE` | The profile is active and cannot be deleted or switched to. |
| `PROFILE_ARCHIVE_MISSING` | A needed verified archive is not in the cache; the message names the package and `modn cache show`. |
| `PROFILE_DRIFT` | A managed winner changed on disk; run `modn doctor`. |
| `PROFILE_EXISTS` | `profile create` names an existing profile. |
| `PROFILE_LAST` | The only profile of an installation cannot be deleted. |
| `PROFILE_NOT_FOUND` | The named profile does not exist. |
| `SEED_QUOTA_EXCEEDED` | Seeding the archive would exceed `seed.quota`. |
| `SEEDING_DISABLED` | `modn serve` found `seed.enabled` off; run `modn seed <mod>` and accept the disclosure first. |
| `STATE_ERROR` | Manager state cannot be read or written. |
| `STATE_SCHEMA_MISMATCH` | Manager state database uses a different schema version or layout than this Modn build; recover any pending transaction with the earlier build or move `state.sqlite` aside to start fresh. |
| `UNDO_CONFLICT` | A later operation changed a package or file that the undo target owns. |
| `UNDO_FAILED` | Default code of `modn undo`. |
| `UNDO_NOT_FOUND` | No committed operation matches the undo target. |
| `UNDO_SOURCE_MANUAL` | The target release has a manual source and cannot be downloaded again. |
| `ADOPT_FAILED` | Default code of `modn adopt`. |
| `ASSET_FAILED` | Default code of `modn asset`. |
| `AUTH_FAILED` | Default code of `modn auth`. |
| `BUCKET_FAILED` | Default code of `modn bucket`. |
| `CACHE_FAILED` | Default code of `modn cache`. |
| `CONFLICTS_FAILED` | Default code of `modn conflicts`. |
| `DOCTOR_FAILED` | Default code of `modn doctor`. |
| `GAME_FAILED` | Default code of `modn game`. |
| `INSPECT_FAILED` | Default code of `modn inspect`. |
| `INSTALL_FAILED` | Default code of `modn install`. |
| `LIST_FAILED` | Default code of `modn list`. |
| `MODULE_FAILED` | Default code of `modn module`. |
| `PIN_FAILED` | Default code of `modn pin` and `modn unpin`. |
| `PLAY_FAILED` | Default code of `modn play`. |
| `PROFILE_FAILED` | Default code of `modn profile`. |
| `RECOVER_FAILED` | Default code of `modn recover`. |
| `SCAN_FAILED` | Default code of `modn scan`. |
| `SEARCH_FAILED` | Default code of `modn search`. |
| `SEED_FAILED` | Default code of `modn seed` and `modn serve`. |
| `UNINSTALL_FAILED` | Default code of `modn uninstall`. |
| `UPDATE_FAILED` | Default code of `modn update`. |

## Additional commands

- `modn scan --path <game>` and `modn doctor --path <game>` read the game root and a module's content root. Content-root entries are labelled `content`. See [inventory.md](inventory.md).
- `modn bucket known [--json]` prints the community buckets that the installed official `main` copy lists, in name order, without network access. Human output prints one line per bucket with its name, kind, fingerprint and source, then the description; `--json` prints a `buckets` array whose entries have `name`, `kind`, `source`, `revision` (null when absent), `description` and `fingerprint`. An empty or missing list exits 0.
- `modn bucket sync <name>` without `--source` resolves an unregistered name from the `main` list and performs the usual signed sync. The listed `fingerprint` must equal the fetched `catalog.pub` key ID, checked before signature verification and before any write; a mismatch reports `BUCKET_FINGERPRINT_MISMATCH` and writes nothing. `--revision` needs `--source`. A known sync registers an ordinary community bucket and grants no module trust; run `modn bucket trust-modules <name> --yes` to trust its modules. A name that is neither registered nor listed is refused with a hint to run `modn bucket known`. See [buckets.md](buckets.md#known-community-buckets).
- `modn bucket sync <name> --source <remote> --revision <reference>` registers a Git catalog. The first sync pins the signer key and the optional revocation key. A later sync refuses an unrelated key change and follows a signed rotation or revocation. See [sources.md](sources.md) and [buckets.md](buckets.md#catalog-key-rotation-and-revocation).
- `modn bucket sync <name> --source <url>.zip` registers a signed ZIP catalog. Modn verifies it in staging before publication, and `--revision` is refused. The source must be `https://`, or an absolute local ZIP path for offline testing. See [buckets.md](buckets.md#community-catalog-sources).
- `modn bucket sync` and `modn update` try the registered primary and then the mirrors that the latest verified revision lists. A signed `relocation.json` moves the registered primary. See [buckets.md](buckets.md#mirrors-and-relocation).
- `modn bucket sync <name> --key <RW...|file.pub>` follows the catalog signer key. Sync tries the registered hosts first. When every host fails to fetch, it looks up the key's signed record on the Mainline DHT, verifies its hosts, fetches from them and checks the record digest. The registration moves to the record's hosts only after the catalog verifies. `--republish` stores the author's signed record on the DHT again during each sync; it is off by default. `modn catalog announce` publishes the record. See [buckets.md](buckets.md#follow-a-catalog-by-its-signer-key).
- `modn bucket list --json` reports `source_kind` as `git` or `zip` for a registered catalog, `primary` as `{"kind":"git","remote":...,"revision":...}` or `{"kind":"zip","url":...}`, and `mirrors` as the ordered tagged list. Text output shows the primary and the mirror count. The existing keys stay. A signed catalog also reports `signer_key_id`, `revocation_key_id` when it pinned an offline revocation key, plus `previous_signers` and `revoked_signers` arrays when non-empty.
- `modn scan --match <archive>`, `modn scan --match-cache` and `modn scan --match-catalog <mod>` rank adoption candidates for unmanaged files with per-file evidence. They write nothing to the game; `--match-catalog` may add the release to the archive cache. See [lifecycle.md](lifecycle.md#finding-adoption-candidates).
- `modn scan --cluster` groups unmanaged files by folder and modification time, and writes nothing. See [lifecycle.md](lifecycle.md#group-unmanaged-files).
- `modn adopt <archive> --dry-run` previews manual adoption. Commit requires `--acknowledge --yes`. `modn adopt --catalog <mod>` uses the verified catalog release in place of an archive.
- `modn uninstall <package> --force --yes` approves cleanup of modified owned files.

[lifecycle.md](lifecycle.md) defines adoption and cleanup authority, refusals and recovery.
[mcp.md](mcp.md) and [desktop.md](desktop.md) describe the companion interfaces.
