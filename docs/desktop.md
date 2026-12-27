# Windows desktop app

Modn Desktop is the Windows window over the `modn` CLI. It lists game
installations, shows a mod library and runs one-click operations. The
[CLI](cli.md) remains the only writer of game files.

## Architecture

The app is a Tauri 2 program in the root Cargo workspace at
`apps/modn-desktop`. Its manifest names `tauri` and `tauri-plugin-dialog` for
Windows targets only. `cargo build -p modn-desktop --locked` builds
`target/debug/modn-desktop.exe`.

`tauri.conf.json` sets `frontendDist` to `ui`, so the executable embeds the
frontend. The UI is plain HTML, CSS and ES modules in `apps/modn-desktop/ui/`.
It uses no bundler, no package manager and no Node toolchain. `build.rs`
declares the 5 domain commands (`cli_query`, `cli_write`, `theme`, `nxm`, `host`) to `tauri-build`.

On other platforms the entry point prints that Modn Desktop requires Windows
and exits 1. Linux builds compile no webview library.

## Security

The webview runs under a strict content security policy. It allows only
`'self'` for scripts, styles and fonts. It allows images from `'self'`, `data:`,
`http://modn-theme.localhost` and `http://modn-media.localhost`. It connects only to `ipc:` and `http://ipc.localhost`. Object, base,
frame and form sources are `'none'`.

The main window capability grants `core:default` and the app's own 5 domain commands (`cli_query`, `cli_write`, `theme`, `nxm`, `host`), each backed by a closed `#[serde(deny_unknown_fields)]` operation enum.
`build.rs`, `capabilities/default.json` and the webview API, which `ui/js/api.js`
re-exports from its domain modules under `ui/js/api/`, list the same names, and
the command tests compare those lists. An operation that takes no arguments
uses an empty struct variant, because serde applies `deny_unknown_fields` to
struct variants only; the tests reject an extra field on both kinds. The app
loads one plugin,
`tauri-plugin-dialog`, for native pickers and messages. No filesystem, shell or
HTTP plugin is present. The webview can call no file, process or network API of
its own.

Rust shows every native dialog. The folder picker and archive picker return a
path to Rust, and the webview never supplies or edits the chosen folder.

`src/backend/progress.rs` holds the only process-spawn helper. `Backend::call`,
`Backend::call_with_inactivity_timeout` and `Backend::call_with_progress` all
use it. The helper runs the configured `modn.exe` with a fixed prefix,
`--json --state-dir <directory>`, and the arguments that
`src/app/commands/args.rs` builds. It clears the inherited environment, then
forwards only these values when they are set:

- `SystemRoot`;
- `SystemDrive`, when it matches a Windows drive prefix such as `C:`;
- `TEMP`, `TMP`, `APPDATA`, `PROGRAMDATA`, `PROGRAMFILES`, `PROGRAMFILES(X86)` and `USERPROFILE`, only as absolute Windows paths;
- sanitized `PATH`, keeping only absolute or UNC directory entries;
- `LOCALAPPDATA`, unless `--data-dir` replaces it;
- `MODN_CACHE`, `MODN_STORE_LIBRARIES`, `MODN_APPDATA` and non-empty `MODN_NEXUS_API_KEY`;
- `MODN_GAME_MODULES_DIR`, unless `--module-dir` replaces it.

The helper never invokes a shell, never searches `PATH` for `modn.exe` and starts the child
without a console window. A command handler passes it only values that the
handler has checked.

Desktop and the MCP companion share the CLI wire format through
`crates/modn-cli-protocol`: progress events, error envelopes, line splitting,
and the commit-point phase. Desktop keeps only its `std::process` transport
and its Tauri adaptation. It links no `modn-core`.

A command returns the CLI JSON value, or an error object with a stable `code`
and a short `message`. CLI output never reaches the webview.

## Configure and launch

Every configuration path must be absolute. Both `--backend` and `--state-dir`
are optional on a normal Windows install:

- When `--backend` is omitted, Modn Desktop resolves `modn.exe` next to
  `modn-desktop.exe`.
- When `--state-dir` is omitted, Modn Desktop uses `<--data-dir>\modn` if
  `--data-dir` was set, or `%LOCALAPPDATA%\modn` otherwise.

Explicit options override those defaults: `--backend` must name an existing
`.exe` file, `--state-dir` selects an isolated manager state directory, the
optional `--data-dir` sets the backend's `LOCALAPPDATA` for the official bucket,
the optional `--module-dir` selects a development module directory, and the
optional `--evidence-dir` records backend arguments, exit codes and output.
`--register-nxm-handler` and `--unregister-nxm-handler` change the `nxm://`
handler and exit; add `--silent` to skip the confirmation dialog and Tauri
runtime initialization (used by the NSIS uninstaller). See [Nexus links](#nexus-links).
Treat evidence as sensitive local data.

```powershell
$app = (Resolve-Path target/debug/modn-desktop.exe).Path
$backend = (Resolve-Path target/debug/modn.exe).Path
& $app --backend $backend --state-dir C:\ModnDesktop\state --data-dir C:\ModnDesktop\data
```

The app needs a trusted game module for each game it detects or launches. Load
one with the CLI first. A startup configuration error appears in a native error
dialog, and the app exits 1.

## Screens

The app has one window and three screens. The rail links to Home, and each
screen uses a hash route.

### Home

Home runs detection each time it opens, including at launch. It lists
registered installations and detected game installations that Modn does not
manage. A detected card appears in grayscale and carries the store name.

One click on a detected card registers that installation. Registration writes
manager state only and changes no game file. A failure reason appears on the
card. **Scan** repeats registration listing and detection.

If an existing `state.sqlite` uses another Modn schema version or table layout
(`STATE_SCHEMA_MISMATCH`), Home shows an incompatible state database card
explaining how to run `modn recover` with the earlier build or move
`state.sqlite` aside, along with **Open state folder** (`open_log_folder`) so
you can inspect `log.txt` or rename `state.sqlite` without opening a game.

**Add** opens a menu of supported game ids. It then shows the native folder
picker from Rust and registers the chosen folder.

**Remove from Modn** appears only when the installation owns no managed
package. A native confirmation states that Modn only unregisters the
installation and that every game file stays on disk.

### Library

The Library shows one game installation. It lists bucket entries and managed
packages in a grid. Each tile shows the mod name, its bucket and version, and
its state, the authors, and up to three tags of the catalog entry. A native
code mod also shows a `Native code` tag. The name opens Mod details.

**All**, **Installed** and **Available** filter the grid. The search field
matches the mod ID and the name. It filters the grid at once and queries the
bucket after a short pause. **Tag** keeps the mods with one tag. **View** picks
**Name**, all mods sorted by name, or **Featured**. Featured appears only when
`main` publishes the `featured` collection for the game. It shows those mods in
the collection order. A selector appears when the game has several
installations.

**Update all** updates each installed mod that has a newer release and no pin,
one after another. It stops at the first refusal and names the mod. Update that
mod from its tile, where an approval ask can cover native code or executables.
The grid shows no thumbnails, because Modn downloads images only after a click
in Mod details. The catalog has no release dates, so the grid has no Recently
updated view.

**Play** launches the selected installation. **Install archive** opens the
native archive picker and installs the chosen ZIP or 7z file. **Import pack** opens a picker for a pack lockfile and
runs `modn pack import --yes` on it, so the missing packages install as one
stack with one undo. A pack release with a manual source cannot import from the
app, because the app supplies no archive files. **Recent** lists
the operations of the game, newest first, each with **Undo**. A tile offers
**Install**, **Update** or **Uninstall** for the state it shows.

An installed tile also offers **Pin** or **Unpin**, which run `modn pin` and
`modn unpin`. A pinned package shows a `Pinned` tag, and an update skips it.
A pin changes manager state only, so it asks for no confirmation.

When a write or the Library load fails with `PENDING_TRANSACTION`, the Library
shows **Recover**. One click runs `modn recover --yes`, which can roll back
interrupted game changes. Then it reloads the Library.

When the installation holds no managed package, the Library asks
`modn collection suggest`. If `main` suggests a collection for the game, a
sheet above the grid lists its mods that are not installed, each one checked.
**Install selected** installs the checked mods as one stack through
`modn collection install --skip`. Checking a mod with the `Native code` tag
approves its native code. **Not now** runs `modn collection decline`. Either
answer is remembered, so the sheet does not come back. The sheet does not yet
detect mods that are present but unmanaged; Modn has no rule that maps a
scanned file to a catalog mod.

The **Collections** card lists the collections of every bucket for the game,
from `modn collection list --game`. Each row shows the collection name, its
bucket, its mod count and its summary. **Install collection** installs the
collection mods that the installation does not hold as one stack, through
`modn collection install` with no `--skip`. A native code mod or an executable
asks for approval first. The card includes community buckets, but Modn
suggests only a `main` collection. The card is hidden when the game has no
collection.

### Mod details

Mod details shows one mod of one installation. The header shows the name, the
version and bucket, the description, the authors and tags, and the state.

When the catalog entry pins images in `media`, the view shows **Show images**.
Modn downloads no image before that click. The click runs `modn media` through
the backend, which downloads and verifies each file into the cache. The webview
then reads each file from the `modn-media` protocol. The protocol serves only
the files that the CLI returned. It checks the size, the BLAKE3 pin and the
image signature again before it serves a file, and it answers 404 otherwise.
The webview never requests a media URL.

The main action is the one that fits the state: **Install**, **Update** or
**Uninstall**. Without an installation, or without a bucket entry for an
uninstalled mod, the button stays disabled with a short reason.

**Details** is a collapsed section. It reads the install plan only when it
opens. It lists each file operation as `Write` or `Remove`, the blockers with
their short reasons, the file count and the approval note. It never blocks the
main action.

**History** lists the operations of this mod, newest first, each with **Undo**.
**Copy diagnostics** runs `modn doctor` through the backend and copies the
pretty-printed JSON report. A release build writes the system clipboard, so the
copy needs no focused webview and works while another app holds the foreground.
A build with the `verification` feature writes the report to the file named by
`MODN_VERIFY_CLIPBOARD_FILE` instead and never reads or writes the system
clipboard. An unset, empty or unwritable path returns `CLIPBOARD_FAILED`. The
desktop verifier uses that file, deletes it before the click and checks that it
holds the doctor report.

**Open log folder** opens the manager profile folder in Explorer. The folder
holds `log.txt`, the diagnostics log that [cli.md](cli.md#diagnostics-log)
describes. The CLI logs each failure it reports with an error code. The
desktop logs the failures the CLI cannot report: a timeout, a backend that
does not start, invalid JSON, lost output or a refusal without an error code.
Desktop entries have `"source":"desktop"` and the CLI operation, and their
details can hold the backend stderr that the window never shows. A cancel is
not logged. A build with the `verification` feature writes the folder path to
the file named by `MODN_VERIFY_OPEN_FILE` instead of opening Explorer, and an
unset or unwritable path returns `LOG_OPEN_FAILED`.

## Appearance
**Theme** also sets the app appearance: **System**, **Light** or **Dark**. System is the default and follows the Windows app theme.
The choice belongs to the app, not to a game. Modn stores it as `appearance.json` in the manager profile.
Modn applies it before the first paint, so the title bar, the window background and the page agree. It reacts to an OS theme change while System is selected.
A game theme still overrides the appearance colours in the `theme` cascade layer.

## Themes
A game can carry a theme for the app. A theme changes colours, typography, spacing and layout through the stable hooks in [themes.md](themes.md).
**Theme** in the top bar opens the Theme panel. The panel shows the appearance choices, then the active theme name and its source label, such as `main bucket` or `local registry`, or `Default theme`.
It lists the themes that the active game has in the `main` bucket, in trusted buckets and in the local registry.
Choose a theme, choose one of its variants or `No variant`, then select **Use theme**. The selection belongs to the game, so every other game keeps its own theme or the default.
Two overlapping resolves keep the newest answer. The older call answers `{"stale": true, "game": "<game>"}`, changes nothing in Rust and applies nothing.
**Use default theme** calls `select_theme` with `theme: null`, which stores the explicit none choice, so the game keeps its default look even when it has an official theme. The theme sheets are removed at once.
**Import theme** opens the native folder picker and registers the chosen local theme. Modn validates the folder before it copies anything. A refused theme lists at most 50 problems, one line each, in the form `<rule-id>: <message>`.
A theme that Modn cannot validate or load never breaks a screen. The app removes the theme sheets, shows the default theme and shows one toast that names the rule and the file. The toast shows once per game, theme, variant and text, and it does not repeat on each screen. A failed resolve also removes the previous game's sheets, and a late answer for a game the user left applies nothing. When a theme resolves, a diagnostic about another theme of the same game does not toast.
Start the app with `--default-theme` to turn themes off for that session. The panel says `Themes are off for this session` and disables its buttons.
Destructive confirmations are native dialogs, so no theme changes them. The install review and the approval prompt keep the application's colours and fonts, so a theme cannot hide their text.
Theme CSS applies in a `theme` cascade layer, below the `app` and `protected` layers. The protected regions' colours, fonts and safety properties are literals in `ui/css/protected.css`.
The Theme commands need a `modn` build with the `theme` commands. With an older build the app keeps the default theme, and the panel says that themes are unavailable. It shows no error toast.
## One-click operations

Install, update, uninstall, undo and play take one click. Install archive takes
one click and one file choice. Install archive runs the dry run in that same
click. Catalog install, update and uninstall pass `--yes`, and the CLI builds
and checks its plan inside that call. A stale screen cannot force a write.

A blocked plan shows its reason on the button and disables it. A write starts
on the click. Blocked codes include `PLAN_BLOCKED`, `PLAN_STALE`, `CONFLICT`,
`DEPENDENCY_MISSING`, `ALREADY_INSTALLED`, `DIGEST_MISMATCH`,
`PENDING_TRANSACTION` and `ARCHIVE_INVALID`.

A native injector or an executable mod asks once per mod. Install, update and
archive ask in place, with **Allow** and **Decline**. **Allow** resends the
operation with `--allow-native-injector` or one `--allow-executable <path>` per
uncovered path. Each path must be game-relative and cannot start with `-`.
Undo reports the same refusal as a message instead of an ask.

The CLI stores an approval per game installation, bucket and mod, and only
after the write commits. A later release that adds native code or an executable
path is uncovered again, so the app asks again.

Owned cleanup is not offered in one click. The argument builders emit no
`--force`; that CLI command keeps its own confirmation.

### Adopt existing files

Mod details show **Adopt existing files** for a catalog mod that Modn does not
manage. One click runs `modn adopt --catalog <mod> --dry-run`. When the preview
has no blockers, the app runs `modn adopt --catalog <mod> --acknowledge --yes`.
The CLI acquires the verified catalog release, checks the size and BLAKE3
digest of every file in the game and records ownership. Game files never
change. A file that does not match refuses the adoption and records nothing.

### FOMOD options

**Install archive** asks `modn fomod show --if-present` about the chosen
archive. An archive without a FOMOD installer installs as before. For an
archive with one, the library shows a wizard with each visible step, group and
option. The wizard starts with the installer's defaults. It evaluates step
visibility and option types from the flags that earlier choices set, as the
CLI does. It marks required options as chosen and not-usable options as
unavailable. It names each group whose choices break the group rule and keeps
**Install with these options** disabled until no problem is left.

Install passes the choices to Rust, which accepts only the selections shape,
writes it to a temporary file and runs `install <archive> --fomod=FILE
--dry-run`. When the plan is reviewable, the app runs the install with
`--yes` and the plan's `--review` identity, then removes the file. **Cancel**
closes the wizard without a change.

Errors show one short sentence, chosen from the stable code. Raw CLI text is
never shown. An unknown code falls back to a generic sentence that points to
Copy diagnostics.

## Nexus links

A Nexus "Mod Manager Download" link (`nxm://...`) opens in the desktop app.
The app runs as one instance. A link that starts a second instance goes to the
running window, and that window comes to the front. A link on the first
launch also opens.

The app keeps each link in Rust and gives the webview only an opaque handle,
such as `nxm-1`. The key never reaches JavaScript, the DOM or a theme. The app
holds at most 8 links; a new link drops the oldest.

The app resolves the link with `modn nxm resolve`. When a current catalog
release matches, the details screen of that release opens on the game's first
installation. **Install** then passes the link to the CLI with `--nxm`, and the
app forgets the link after the install commits.

When no catalog release matches but one game module declares the link's Nexus
domain, the resolve result names that game with an empty match list. The
library of that game opens on its first installation. Rust then downloads the
archive into the verified cache with `install <link> --dry-run --download` and
shows the typed plan in the protected install review. **Install** in the
review commits that plan with `--yes --review`. Rust forgets the link after
the commit. **Cancel**, or closing the review, also forgets the link. When the
downloaded archive has a FOMOD installer, the wizard opens instead of the
review. Its choices go through the same reviewed commit, with
`--fomod=<selections file>`. An approval ask for native code or executables
stays in the protected prompt layer. A theme cannot hide or change the review,
the ask, or their buttons.

Each failure shows one message and forgets the link, except a failure on the
review itself, which keeps the link until the user cancels:

| Code | Cause |
| --- | --- |
| `NXM_INVALID` | The link is malformed, expired or unsupported. |
| `NXM_UNMATCHED` | Modn could not match the link to a game or a catalog mod. |
| `NXM_NO_GAME` | No game module declares the link's Nexus domain, and no catalog match names a game. |
| `NXM_OLDER_RELEASE` | Only an older release names the file; only the current release installs. |
| `NXM_NO_INSTALLATION` | Modn knows no installation of the matched game. |
| `NXM_EXPIRED` | The app no longer holds the link. Click it again on Nexus Mods. |

### Register the handler

The Games screen has the setting **Open nxm:// links from Nexus Mods in
Modn**. The checkbox shows whether the current command of the registration is
the one Modn wrote. Checking it registers the app with its current backend
configuration; clearing it gives the scheme back, as `--unregister-nxm-handler`
does. The note under the checkbox reports the result, or that another program
opens the links now. When Modn cannot read the current handler, the checkbox
stays disabled and the card offers Retry, so the setting never starts from an
unknown state.

The app does not register itself on its own. To register without the window,
launch it once with `--register-nxm-handler` and the usual configuration:

```powershell
& $app --backend $backend --state-dir C:\ModnDesktop\state --register-nxm-handler
```

The app writes the current user's `HKCU\Software\Classes\nxm` registration.
The command replays the executable, `--backend`, `--state-dir` and each
optional directory, then the link. The app shows the result in a dialog and
exits without a window. A path that holds `"` or `%` is refused.

`--unregister-nxm-handler` gives the scheme back. The app records the
handler it replaced and restores it. When the app created the registration,
it removes the whole key. When another program took the scheme after Modn,
the app leaves that handler in place. The flag needs no other argument.

A second run with the same configuration changes nothing. A run with another
configuration rewrites the command and keeps the recorded previous handler.

The app does not sign in to Nexus Mods. Run `modn auth nexus login` to sign
in with Nexus SSO, or `modn auth nexus set` to store an API key.

## Progress, cancel and time limits

The button shows the running phase. A download with known bytes shows a
percentage; other phases show their name. A thin progress bar fills the bottom
edge inside the button. The button is **Cancel** while the operation runs.

The app writes one `cancel` line on stdin. The CLI stops at its next safe
point, and a cancel before the commit leaves the game unchanged. A cancelled
run shows `Cancelled. Nothing changed.`

After the CLI reports the `commit` event, the button becomes **Finishing...**
and cannot be cancelled. The app then waits for the CLI to finish or roll back.
A stderr line that is not a well-formed progress event or error envelope is
ignored.

Every write call uses the inactivity timeout, including game registration and
play. The default is 120 seconds and any output resets the timer. For a call
with progress events, expiry sends `cancel`, waits 15 seconds, then kills the
process; after the `commit` event no inactivity kill applies. A call without
progress events never kills the process after its result starts on stdout.
`modn play` returns when the CLI exits, so a started game cannot hold the call
open. A call that times out returns `BACKEND_TIMEOUT`.

Read-only calls keep their 60-second deadline and a 1 MiB bound per output
stream. A call that exceeds either bound is killed and reported.

The archive check accepts a regular ZIP or 7z file up to 4 GiB. The app hashes
the archive and runs the dry run. It decodes the typed plan document and
refuses a malformed one. Before the write, it runs the dry run again and
compares the archive digest and the review identity. The install passes
`--review <identity>`, so the CLI also refuses a changed plan with
`PLAN_STALE`.

The window refuses to close while a backend call runs, and a native message
says that Modn is still working. A killed write can leave a pending
transaction. Use the CLI doctor and recovery commands before a retry.

## Undo

Each finished operation shows a toast such as `Install done`. The toast offers
**Undo** for eight seconds. **History** in Mod details and **Recent** in the
Library offer the same action on older operations. The app has no separate
History page.

## Build and checks

Run these commands from the repository root:

```powershell
cargo build -p modn-desktop --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo test -p modn-desktop --all-features --locked
```

The `verification` feature adds a fixture backend and enables the backend
contract test. A normal build omits the fixture backend. The UI tests read the
shipped HTML, CSS and JavaScript files. Windows CI runs the desktop contract
tests with all features.

## Verification

`cargo test -p modn-desktop --all-features --locked` runs the backend contract
tests. They cover argument vectors, refusals, bounded output, the environment
allowlist, progress order, cancel before and after the commit, and the
inactivity timeout.

The checked-in
[desktop verifier skill](../.agents/skills/verify-modn-desktop/SKILL.md) drives
the Tauri window through Windows UI Automation. It runs journeys against
disposable fixtures: detection, progress and cancel, lifecycle, approvals,
themes, appearance, collections and recovery. The fixtures supply
a generated bucket contract v2 `main` bucket, a fake Steam library and the real
`modn.exe` where a journey needs them. The verifier never reads the real
`%LOCALAPPDATA%\modn`, a real game or a real store. It refuses a `modn.exe`
built without the test overrides, because that binary would use the real Steam
library and real game folders. See the skill for the
journey table, evidence and limits.

Run it from the repository root:

```powershell
uv run --no-project python .agents/skills/verify-modn-desktop/scripts/verify.py --build
```

It needs Windows 10 or later with WebView2, an unlocked interactive desktop,
`uv` and Python 3. The `catalog` journey also needs 7-Zip. `--build` needs
`cargo`; the journeys themselves do not. Without `--build`, pass `--app`,
`--cli` and `--test-backend`, or set `CARGO_TARGET_DIR` to the directory that
holds the built binaries. The `--cli` binary needs the
`modn-core/test-instruction-budget` feature, so the fixture store and
content-root overrides apply.

The UI behaviour tests live in `apps/modn-desktop/tests/ui_node.rs` and
`apps/modn-desktop/tests/js`. When `node` is on `PATH`, the test runs
`node --test` and prints the version. When `node` is missing, a local run
prints a skip message and passes. When `CI` holds a non-empty value, the same
test fails with a message that names CI, node and PATH. The CI workflow prints
the Node version with a `node --version` step.

The verifier proves the window and the listed operations on fixtures. It does
not cover a real game, Windows 10 hardware or a real store client.

## Limits

The app does not offer adoption from a local archive, forced cleanup, bucket
update, module management, Nexus authentication or cache commands. Use the CLI
for each of them.

It has one window and no built-in updater. `tauri.conf.json`
keeps bundling inactive for fast local builds and tests, while
`tauri.bundle.conf.json` builds the per-user NSIS installer
(`Modn_<version>_x64-setup.exe`) with `modn.exe` bundled as a sidecar. The
release workflow publishes the installer, `modn-windows-x64.zip`,
`modn-desktop.exe`, `modn.exe`, their checksums and `install.ps1`; the
`verification` build stays isolated in the separate `modn-verifiers-<tag>`
workflow artifact.

The app shows managed package IDs and does not infer ownership from scanning. A
game installation with managed packages cannot be removed from Modn. A mod
that is not a bucket entry opens Mod details only after it is installed. A
download shows a percentage only when the CLI reports a byte total.

A backend that does not answer and a forced process termination can leave a
pending transaction. Read the visible failure, then use the CLI doctor and
recovery commands.

## Licensing

Modn Desktop uses Tauri 2 and its official crates (Apache-2.0 OR MIT), `clipboard-win`
(BSL-1.0), and transitive Windows crates under permissive and MPL-2.0 licenses.
The root `Cargo.lock` records the full dependency graph, and
[third-party notices](../apps/modn-desktop/THIRD_PARTY_NOTICES.md) holds the
generated audit of all 257 Windows non-dev crates (including MPL-2.0 source
availability and full license texts), verified in CI by
`.github/scripts/generate_desktop_notices.py --check`.
