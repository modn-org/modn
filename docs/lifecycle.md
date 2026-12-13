# Managed content lifecycle foundations

These APIs extend Rust ownership. They do not authorize deleting arbitrary paths.
Verification uses disposable fixtures. No real-game compatibility or deployment validation is claimed.

## REDmod content

The Cyberpunk game module in the official `main` bucket ([modn-org/main](https://github.com/modn-org/main)) provides the REDmod policy.
`modn bucket update` fetches that module into the local `main` copy.
The core content validator and lifecycle tests retain their full assertions.

The Cyberpunk Lua policy recognizes one canonical `mods/<name>/info.json` package.
It retains `<name>` and accepts associated files under `archives`, `scripts`, and `tweaks`.
It rejects mixed layouts, multiple names, noncanonical directory casing, and occupied package directories.
The metadata preview does not extract or validate file contents.

The Lua proposal marks `info.json` with the generic `json-object` content kind.
Rust validates that bounded payload after extraction into manager staging, before any game write.
The payload must contain a JSON object and use at most 65,536 bytes.
This check does not validate the complete REDmod vendor schema.
Other games can use the same content kind without a Rust game adapter.

Use `planning::preview` with a `PlanRequest` and `Store::install_operations_zip` through the normal install path.
Use `inventory::scan_with_ownership_for` and `inventory::doctor_with_ownership_for` for managed inventory and diagnostics.
The Lua scanner retains directory-only REDmod detection. Rust reports individual claims in `owned_files` with package IDs and integrity status.
The directory detection remains unmanaged because individual file claims do not confer directory ownership.
Use `Store::uninstall` for normal removal.

The first MVP does not invoke REDmod deployment or undeployment.
It does not verify game compatibility, vendor schema semantics, generated deployment output, or activation state.
Tool presence remains a diagnostic hint. Content installation does not require the deployment executable.

## Explicit manual adoption

Call `planning::preview` with `PreviewMode::Adoption` for a metadata preview.
Show the selected files and the archive BLAKE3 pin before requesting acknowledgement.
The preview permits existing targets. It grants no write authority and does not verify target contents.

Call this API after explicit acknowledgement:

```text
Store::adopt_archive(
    game_id, game, archive, reviewed_blake3,
    transactions::AdoptionApproval::Acknowledged,
)
```

`AdoptionApproval::Denied` refuses without recording ownership.
The API regenerates the current module proposal under the manager lock.
It rejects changed archives, blocked proposals, missing files, unsafe paths, ownership collisions, and recorded conflicts.
Every selected target must match its archive member by byte size and BLAKE3 digest.
Rust records individual file claims and archive provenance in one SQLite transaction.
It creates no game file, directory claim, or claim over unknown descendants.
Normal install still rejects existing unmanaged files. It may share a path with
another managed package, subject to profile priority.

Adoption currently uses local ZIP or 7z archives without catalog identity or dependency registration.
Archive BLAKE3 identifies provenance. The schema does not distinguish adopted packages from installed packages.
Tool-executable permission grants are unavailable through the adoption API.
The existing filesystem race limitations still apply when another process changes game paths concurrently.

## Approved cleanup of modified owned files

Call `Store::cleanup_owned(game, package_id, transactions::CleanupApproval::Approved)` after explicit approval.
`CleanupApproval::Denied` refuses without changing game bytes or ownership.
The API selects a managed package ID within the selected installation.
It accepts no raw-path removal list.

Cleanup removes recorded files individually, including modified files inside an exclusive directory.
It preserves unrecorded descendants, other managed packages, and unsafe or replaced directories.
It rejects missing owned files and packages required by another package.
It retains exclusive directories. Empty manager-created parents use the existing pruning rules.
Normal `Store::uninstall` retains its strict checks.

Cleanup journals current file digests and retains hard-link backups until the ownership commit.
Automatic rollback restores current bytes on failure.
`Store::recover` restores interrupted cleanup using the same witnesses.
Recovery verifies recorded exclusive-directory identities before restoring files.
Changed paths or witnesses stop recovery and preserve the remaining evidence.

## CLI commands

The CLI registers these explicit commands:

```text
modn scan --game <game-id> --path <game> --match <archive> --match-cache --json
modn scan --game <game-id> --path <game> --match-catalog <mod> --json
modn adopt <archive> --game <game-id> --path <game> --dry-run --json
modn adopt <archive> --game <game-id> --path <game> --acknowledge --yes
modn adopt --catalog <mod> --game <game-id> --path <game> --acknowledge --yes
modn uninstall <package-id> --path <game> --force --yes
```

Resolve one installation through the existing selection API before either action.
Adoption dry runs call `preview` with `PreviewMode::Adoption`. Execution passes the reviewed archive digest to `adopt_archive`.
The CLI must require both explicit acknowledgement and mutation approval for adoption.
`modn adopt --catalog <mod>` acquires the catalog release like `--match-catalog`, then adopts that verified cache entry. It replaces the archive argument and keeps the same approvals.
Force cleanup requires `--force` and mutation approval, then calls `cleanup_owned`.
Without `--force`, keep the normal uninstall path.
Never infer either approval from Lua labels, archive contents, scan results, or unmanaged detection.

## Finding adoption candidates

`modn scan --match <archive>` matches the files on disk against a candidate
archive. Repeat `--match` for more archives. `--match-cache` adds every
verified cache entry of the game; each one names its catalog `mod_id` and
`version`. `--match-catalog <mod>` needs no archive from you. It acquires
that catalog release into the verified archive cache, or reuses a verified
cached copy, and matches it like a cache entry. Repeat it for more releases.
Acquisition checks the release's BLAKE3 pin and never writes to the game. A
release that only Nexus serves needs an nxm link, so install or download it
first and use `--match-cache`. The core API is `planning::adoption_candidates`.

For each archive, the game module plans an adoption, and Modn compares each
planned destination with the disk. The evidence for one file is one of these:

| Evidence | Meaning |
| --- | --- |
| `crc32_match` | The file has the member's size and the CRC-32 that the archive header records. |
| `crc32_mismatch` | The file has the member's size but another CRC-32. |
| `size_mismatch` | The file has another size. |
| `missing` | No regular file is at the destination. |
| `managed` | A package of the active profile already owns the destination. |

`confidence` is `exact` when every planned file is a `crc32_match`, `partial`
when some are, and `none` when no file matches or the module cannot plan the
archive. A `none` candidate that the module cannot plan lists its `blockers`.
Candidates are sorted by confidence, then by the number of matching files,
then by archive path. `--json` adds `adoption_candidates` to the scan report;
a scan without `--match`, `--match-cache` or `--match-catalog` is unchanged.

Matching only reads file sizes and contents. It never writes, and it records
no ownership. CRC-32 is evidence, not proof: `modn adopt` still needs
`--acknowledge --yes` and verifies every file's bytes before it records
ownership. An adopted package uninstalls like any other package.

### Group unmanaged files

`modn scan --cluster` groups the unmanaged files that were probably installed
together. Use the groups to choose which archive to match. Files in one folder
form a group unless more than 120 seconds separate neighbouring modification
times. Groups from different folders join when their time spans overlap or lie
within 120 seconds, because one manual install often writes several mod
folders. Managed entries, folders and files whose metadata cannot be read are
left out.

`--json` adds `clusters` to the scan report, oldest first. Each cluster has
`folders`, `first_modified`, `last_modified`, `bytes` and `files`. Each file
has `relative_path`, `bytes` and `modified`, and `root: "content"` when it is
under the content root. Times are seconds since the Unix epoch. A scan without
`--cluster` is unchanged.

A cluster is a hint. A copy that keeps old modification times, or two mods
copied in the same minute, can split or join groups. Clustering reads file
metadata only, writes nothing and records no ownership.

Adoption dry-run JSON wraps the metadata proposal in `plan` and reports `target_contents_verified: false`.
Its top-level `status` is `verification_required` unless the proposal is blocked.
The nested plan status describes metadata only. Target bytes, staged content, ownership, and conflicts remain pending until commit.
Both `--acknowledge` and `--yes` are required; neither flag is inferred or prompted.
`--dry-run` conflicts with approval flags and writes no manager state, game file, or cache file.

Force cleanup accepts a managed package ID or the existing catalog selector syntax.
It rejects `--cascade` and `--include-deps`, so approval covers one package only.
Its dry-run JSON lists individual owned files and `verification_required`.
Missing files, unsafe paths, directory identities, and pending transactions are checked again under the commit lock.
Normal uninstall preserves its existing selection and strict removal behavior.
`modn uninstall` accepts `--progress json`; a cancellation before its commit
point leaves the owned files and records unchanged, and a cancellation after
it is ignored. See [cli.md](cli.md#progress-events-and-cancellation).

The local MCP companion supports its documented ordinary lifecycle subset.
See [MCP startup and limits](mcp.md). It exposes neither adoption nor forced cleanup.

## Verification

`transactions::lifecycle_tests` exercises real Store, archive, path, and file state.
It covers REDmod lifecycle and refusal, atomic adoption failure, authorization, modified cleanup, and recovery.
Its fixed-seed property checks 32 generated payload and approval cases.
Existing destination properties and CLI ownership properties retain their original assertions.

`apps/modn-cli/tests/lifecycle_cli.rs` exercises seven real CLI journeys with copied runtime policy.
It covers independent approvals, exact adoption claims, mismatch and missing-file refusal, unsafe state, confirmed cleanup, exclusive-directory preservation, and help.
Its REDmod journey previews, installs, lists, checks ownership with doctor, and uninstalls a canonical package.
Invalid JSON, noncanonical casing, multiple names, and occupied layouts fail without changing unrelated bytes.
Forced cleanup refuses required packages and preserves their game bytes and manager state.
No REDmod tool or game executable runs.
