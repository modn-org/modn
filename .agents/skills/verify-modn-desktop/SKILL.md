---
name: verify-modn-desktop
description: "Verify the Modn Desktop Tauri window on disposable fixtures, through Windows UI Automation or, for a short check on Linux, WebKitWebDriver: startup detection, install progress and cancel, finishing, the local archive lifecycle, blocked plans, native-code and executable approval, CLI-output containment, play, remove, catalog update and 7z, theme selection and fallback, app appearance, and collections, pins, Update all and Recover."
---

# Verify Modn Desktop

Run this verifier from the repository root on Windows 10 or later, in an
unlocked interactive desktop session with WebView2 installed.
Use it after changes to `apps/modn-desktop/**`, its UI, its backend or its
approval policy. Read [the feature map](features/README.md) before you choose a
narrower journey.

## Run

```powershell
uv run --no-project python .agents/skills/verify-modn-desktop/scripts/verify.py --build
```

Options:

- `--build` runs `cargo build -p modn-desktop --features verification --locked`
  and `cargo build -p modn-cli --features
  modn-core/test-instruction-budget,modn-core/test-provider-server --locked`
  first.
- `--list` prints each journey number and name in run order, then exits.
- `--only <names or numbers>` selects journeys; separate several with a comma.
- `--keep` keeps the fixture directory of the run and prints every kept path.
- `--app PATH`, `--cli PATH` and `--test-backend PATH` replace one built binary
  each.
- `--selftest` checks the dialog helper, the Copy diagnostics activation and
  report-file polling, failure tracking, evidence reporting, the banned-token
  scans and skill front matter against fakes, then exits.

Without `--build`, the verifier reads `modn-desktop.exe`, `modn.exe` and
`modn-desktop-test-backend.exe` from `$CARGO_TARGET_DIR/debug` when
`CARGO_TARGET_DIR` is set, otherwise from `target/debug`.
Use a `modn.exe` built with `modn-core/test-instruction-budget` and
`modn-core/test-provider-server` for `--cli`. The first feature supplies the
fixture store and content-root overrides, and the second one sends each request
for an online mod site to a local server. A CLI without them would read the
real Steam library, install into real game folders and ask the real site. The
verifier searches the CLI binary for the `MODN_APPDATA`, `MODN_STORE_LIBRARIES`
and `MODN_TEST_PROVIDER_SERVER` names. It exits with status 2 before any
journey runs when a name is missing.

Use a `modn-desktop.exe` built with the `verification` feature for the app.
Under that feature the Copy diagnostics command writes the report to the file
named by `MODN_VERIFY_CLIPBOARD_FILE`, and the binary contains that name. The
verifier never reads or writes the system clipboard. A build without the
feature writes the system clipboard, so the verifier exits with status 2
before any journey runs when the name is missing.

When the interpreter lacks a required package, the script re-runs itself under
`uv run --no-project --with uiautomation --with blake3 --with pyyaml python`.
It runs the selected journeys in order, each against a fresh fixture.
It exits 0 only when every selected journey passes.
Each journey prints its status and an `evidence: <path>` line.
The last line is one JSON summary with `status`, `journeys`, `passed`, `failed`,
`assertions`, `seconds` and `results`.
Each result carries the same `evidence` paths as a list.

## Linux

The journeys below drive Windows UI Automation. On Linux,
`scripts/linux_window.py` starts the real window through WebKitWebDriver:

```bash
cargo build -p modn-desktop -p modn-cli --locked
xvfb-run -a python3 .agents/skills/verify-modn-desktop/scripts/linux_window.py --app target/debug/modn-desktop --cli target/debug/modn
```

It needs `WebKitWebDriver` (`webkitgtk-webdriver`, or `webkit2gtk-driver` on an
older Ubuntu), `dbus-run-session`, `xdg-mime` (`xdg-utils`),
`desktop-file-validate` (`desktop-file-utils`) and the Python package `blake3`.
It starts itself again on a private session bus, so that a running Modn cannot
take over the test app.
In one fresh fixture it installs a catalog mod, undoes the install, starts the
game with the Play button, checks that the content security policy blocks a
foreign image, a foreign request and an inline script, and registers and removes
the handler of `nxm://` links.
`scripts/linux_proton.py` adds a Steam library with a Proton game to the fixture
home. The app and then the CLI detect the game, install one mod into the game
folder and one into the Proton prefix, start the game through Steam and undo
both installs. A stand-in for `xdg-open` records the Steam address, so no real
game starts. `HOME` and the XDG folders point into the
fixture. It prints `PASS` with the finished checks, or `FAIL` with the evidence
folder. The folder has a picture when a check of the open window failed.
CI runs it on each change of more than documents, and the release workflow runs
it on the packaged files.

## Prerequisites

- Windows 10 or later with an unlocked interactive desktop and WebView2. A
  service session has no window to drive. Journeys act only through UI
  Automation patterns and window messages sent to windows the verifier owns.
  They never move the pointer, type, or change the focus or the foreground, so
  another app can cover the Modn window or hold the foreground while a journey
  runs.
- Journeys run without visible windows. `App.launch` sets
  `MODN_VERIFY_OFFSCREEN=1` and a `SW_SHOWNOACTIVATE` start-up request. A
  `verification` build then opens its main window without activation and
  without a taskbar button, and moves it to (-32000, -32000). tao drops an
  initial position outside every monitor, so the move happens just after the
  window is created. A release build ignores the variable. UI Automation
  patterns work on the off-screen window. Native message dialogs were not
  checked for placement.
- `uv` and Python 3 on `PATH`. `uv` fetches `uiautomation`, `blake3` and
  `pyyaml` when the interpreter lacks them.
- 7-Zip (`7z`) on `PATH` or in `%ProgramFiles%\7-Zip` for the `catalog`
  journey.
- No Rust compiler for the journeys. `--build` needs `cargo`.

## Journeys

| # | Journey | User action and visible result | CLI or manager-state check | File-bytes check |
|---|---------|-------------------------------|----------------------------|------------------|
| 1 | `detection` | Home shows `Add Balatro at <path> to Modn`; one click makes it `Open Balatro at <path>` | `modn game list` names `balatro` | the game folder is unchanged after detection and after registration |
| 2 | `progress` | the local archive picker accepts `slow.zip`; the button becomes `Cancel`; the toast `Install done` offers `Undo` | the test backend records the write in `write.json` | none |
| 3 | `cancel` | `Cancel` before the commit shows `Cancelled. Nothing changed.` | no write and no new manager state | the state and game folders are unchanged |
| 4 | `finishing` | the commit phase disables the button; closing shows the native `Modn is still working. Wait for the operation to finish.` dialog; the write then completes | `write.json` appears after the dialog is dismissed | none |
| 5 | `lifecycle` | archive install, toast undo, catalog install, uninstall and history undo show `Install done`, `Undo done` and `Uninstall done`; the History tab shows every operation; the Files tab lists the owned files, and its install review reports `No approval needed.` | CLI list and history agree on five operations | each undo and uninstall restores the earlier content bytes |
| 6 | `blocked` | the disabled button reads `Modn blocked this operation. The Files tab of the mod shows the reason.` and opens no dialog | no backend text reaches the window tree | none |
| 7 | `approval` | an ask reads `This change needs your approval.` with `Allow native code through the native injector.` or `Allow these executables:`; `Decline` writes nothing; a release that adds native code asks again | `state.sqlite` table `mod_approvals` stores one row per mod; CLI lists the version | an ask and a `Decline` change no game or content bytes; `Allow` writes the archive bytes |
| 8 | `no-cli-output` | two scans run while the backend prints invalid JSON and then fails; the window stays open | `invalid fixture response` and `fixture refusal` never appear in the window; `log.txt` in the fixture state directory holds desktop entries for the `game` operation that name the invalid JSON and the refusal with its stderr `fixture refusal` | none |
| 9 | `play` | `Play balatro` starts the fixture executable; one UI Automation activation of `Copy diagnostics` in the `More actions` menu shows `Diagnostics copied.` and the report file holds the doctor report. Under `verification` the Rust command writes the file named by `MODN_VERIFY_CLIPBOARD_FILE`, so the activation needs no focused webview and works while another app holds the foreground, and an error toast fails the journey. The journey deletes the file first and never reads or writes the system clipboard. One activation of `Open log folder` writes the fixture state directory to the file named by `MODN_VERIFY_OPEN_FILE`. | the started process id is found by image path and stopped | the game folder is unchanged |
| 10 | `remove` | `Remove from Modn` opens the native Yes/No dialog; `No` keeps the registration and `Yes` unregisters it | `modn game list` lists and then omits `balatro` | the game folder is unchanged after both answers |
| 11 | `catalog` | a catalog install, an update to `Update available`, a toast undo and a genuine 7z install and uninstall each take one click | CLI lists version 1.0.0, then 2.0.0, then 1.0.0 | installed bytes match each release; undo and uninstall restore the earlier bytes |
| 12 | `approval-content-root` | an executable mod for the content-root game asks with `Allow these executables:` and `RootPack/tools/helper.exe`; `Decline` writes nothing; `Allow` installs; the stored approval suppresses the next ask | `state.sqlite` table `mod_approvals` stores one executable approval for the mod; CLI lists the version | the ask and `Decline` change no game or content bytes; `Allow` writes the archive bytes into the content root |
| 13 | `themes` | the Theme control shows the official fallback, applies the `bold` variant, a local theme and a community theme; the local theme enlarges one control in the content of each game page, the collection page and the mod page, and cannot show a hidden tab; the control lists the broken-theme diagnostic and falls back after a digest mismatch; `Use default theme` restores the base height | `theme list` shows official, local and bucket sources; `theme resolve` reports `bold` and `selected`, then `theme: null`; `theme check` refuses the protected theme | fixture theme heights order the button through UI Automation |
| 14 | `workshop` | the first-install sheet `Suggested collection: Essentials` installs both `main` mods in one click and does not come back; the `Available` and `Installed` filters of Browse and a search for `beta` show only the matching tiles; the community `Extras` collection is never suggested and `Install the collection Extras from community` installs it in one click; `Keep Alpha Kit at this version` pins; `Update 2 mods` skips the pin; after an interrupted transaction, `Allow updates of Alpha Kit` offers `Recover the interrupted operation`, which shows `Recovered 1 interrupted operations` | CLI lists both suggested mods at 1.0.0, then the community mod, then `alpha-kit` pinned at 1.0.0 and the others at 2.0.0; `state.sqlite` table `pending_transactions` holds one row before Recover and none after | none |
| 15 | `appearance` | a fresh profile has a dark title bar and stores no choice; the Theme control offers System, Light and Dark; Light then Dark change the native title bar, and a restart keeps the choice; System follows the Windows app theme | `appearance.json` in the fixture profile stores `light`, then `dark`, then `system` | none |
| 16 | `images` | the Alpha Kit tile shows its pinned image, read as pixels of the window, and the mod page shows it without a click; the setting `Show mod images automatically` names the IP address; with the setting off the tile keeps its initials, and `Show images` in the details still loads the image | `images.json` in the fixture profile stores `{"automatic": false}`; the cache file is used with the setting on, not used with it off, and used again after the click | none |
| 17 | `pages` | `Home`, `Browse`, `Installed`, `Collections` and `Profiles` each become the current page; Home counts `2 mods to install`; an install that starts on Browse shows `Install done` on Collections; the mod page shows the author, the bucket, the summary and the installed version, its homepage button asks for exactly that address, and the way back returns to the page before it; the tabs of a mod that is not installed show its required mod with the version rule and the state, the file that an install writes, and an empty history, and the required mod opens its own page; every page and the install bar fit the smallest window | CLI lists `alpha-kit` after the install; UI Automation reports `current=page` for one link | none |
| 18 | `browse` | Home shows the rows `Recently updated` and `Most required by other mods`, no `Featured` row without that collection, and `View all` opens Browse in the same order; Browse shows 30 of 1,000 mods; the tags `ui` and `qol` together list only the mods that have both; `Next page` and the way back from the details keep the tags and the page; a search without a result says `No mods match your search`; the first page and a filter change each take less than 5 s | `modn browse` gives the totals that the page shows; the summary has both times under `measures` | none |
| 19 | `collection` | the page of a collection shows the mod count, the bucket, `0 of 3 installed · 1 unavailable` and the mod that its bucket does not publish; `Install all` shows `Install done`, then the toast undo shows `Undo done`; the page of a mod lists `Required by (1)` and `In these collections (1)`, and that link returns to the collection | CLI lists both published mods after the install, one history operation, and no package after the undo | the undo restores the earlier content bytes |
| 20 | `profiles` | the banner names the active profile and opens the page; the form creates the profile `Clean run` without mods; the review names both mods that turn off and `The switch removes 2 files.`; the switch shows `Switched to Clean run`, and `Switch back` in that toast returns to `default`; the mod page disables a mod, and its tile enables it again; a native Yes/No dialog guards the delete, and the disable of a mod whose archive is not in the cache | `modn profile list` shows the active profile at each step; `modn list` shows the enabled mods | the review changes no byte; the way back, the enable and the delete each leave the same files as at the start |
| 21 | `priority` | the Profiles page lists three mods that write one shared file, winner first; each move says the new place and how many files change their winner, and the review names both mods; `Discard moves` brings the saved order back; two moves apply with one `Apply order`; an edited file shows a refusal | `modn profile list` shows the new order after Apply and the old order after a refusal | the moves change no byte before Apply; after it the shared file has the bytes of the new winner |
| 22 | `conflicts` | the Profiles page names the winner of each shared file and marks each mod in the priority list; `Repair` shows only while a file is not from its winner, and it writes that file; the Files tab of a mod lists the mods that win over it; an edited file shows a refusal | `modn conflicts` reports each file as consistent after Repair | the report changes no byte; Repair changes only the file with the wrong winner; a refused Repair changes nothing |
| 23 | `health` | the health button of the game header says how many problems and warnings the game check found; the panel names each finding and its mod in plain text; after a file goes missing, `Check again` shows one problem, and the start button stays enabled; `Repair` writes the missing file at once; after an outside edit it asks in a native dialog, where `No` keeps the edit and `Yes` brings the file back; an uninstall starts a new check; `Copy diagnostics` copies the report of the open game | the copied report has the same finding codes | the check changes no byte, and after each repair every byte is as Modn installed it |
| 24 | `online` | a game whose module names Thunderstore has a page with that name; the page lists the mods of a local server with their downloads, categories and image, and says that Modn does not review them; a search goes out only with the `Search` button; the page of a mod shows its versions, and `Open on Thunderstore` asks for exactly its address; the way back keeps the search; a server that fails shows one sentence and `Try again`; `Install` on the page of a mod shows a review of the mod and the mod it needs, and then installs both; a newer version on the server gives `Update`, its toast has a working `Undo`, and the `Installed` page links the mod to its online page, where `Uninstall` removes it | the server gets no request before the page opens, a repeated search asks it only once, and each request has only the headers `Accept`, `Accept-Encoding`, `Host` and `User-Agent`; CLI lists no package before `Install`, two after it, and only the needed one after `Uninstall`; the mod file holds the text of the shown version after each step | the game folder is unchanged |

Journey 7 proves the policy of issue #152. A native-code or executable mod asks
once per mod. A new release that adds native code asks again.
Forced cleanup is not offered by the app. Catalog adoption, the FOMOD wizard and
the nxm handler setting have JS and Rust tests but no journey yet; a journey for
the nxm setting would write the real `HKCU\Software\Classes\nxm` key.
Journey 12 proves the executable ask on the content-root Balatro fixture, where
the release writes into `appdata/Balatro/Mods` and the approval lives in
manager state. Journey 7 keeps the native-code and tools-game cases.
Journey 6 proves that a blocked plan shows its reason and never asks.

Journeys 1, 2, 3 and 8 cover the Milestone 6 exit gate: detection at
startup, install progress and cancel, cancel before the commit with the game
unchanged, and no CLI output in the window.

## Fixtures and safety

Every fixture is a fresh `modn-desktop-fixture-*` directory under the system
temporary directory. Its evidence lives in a separate
`modn-desktop-evidence-*` directory there.

Inside the fixture:

- `state/` is the `--state-dir` profile. A real-CLI journey must write the
  generated bucket contract v2 `main` bucket to `state/buckets/main`
  (`Fixture.main_bucket`). The CLI loads the official copy from the selected
  profile, and `game add` and `doctor` fail without it.
- `data/` is `LOCALAPPDATA` and the `--data-dir`.
- `appdata/` is `MODN_APPDATA`, the content root for installed mods.
- `steam/` is a fake Steam library with one manifest for the journeys that
  detect a store installation.
- `archives/` holds the ZIP and 7z files the journeys pick.

The verifier never reads the user's real `%LOCALAPPDATA%\modn`, a real game or a
real store library. The app forwards only its environment allowlist, so each
journey passes `--state-dir`, `--data-dir` and, when the fixture has modules,
`--module-dir` explicitly.

A fixture that detects, registers or starts a game uses a byte copy of a signed
Windows binary. Other fixtures write a short marker for an executable that no
journey starts. Nothing is compiled, so no unsigned stub exists for Windows
Defender to quarantine. For `play`, the fixture is a byte copy of the signed
`systeminfo.exe`, a console program that reads system facts and stays alive
about three seconds with the small environment the app forwards. The hidden
console of `modn play` gives it no window, and the journey fails when any
visible window or dialog of the
fixture image appears. The journey stops only the process id that `play`
started. An earlier compiled stub was flagged as `Trojan:Win32/Bearfoos.A!ml`,
a false positive, and a copied `mstsc.exe` showed error dialogs. Never add a
Defender exclusion.

UI Automation addresses only the Modn window of the process id the verifier
started. Other windows are never enumerated for interaction.

## Evidence

The evidence directory is always kept. It holds the `uia-*.txt` snapshots,
`launch.json`, `app-stderr.txt` and the journey JSON files.
The `play` journey also writes `diagnostics.json`, which records the report
file's keys and the fixture installation it names.
Each journey prints its evidence path as an `evidence: <path>` line, and its
result in the JSON summary repeats the path in `evidence`.
Record those paths, whether or not the run uses `--keep`.
With `--keep`, the fixture directory stays too and the run prints its path.
Classify this evidence as **sensitive**: paths and backend output can identify
local data. Review it before you upload it.

## Cleanup

Each journey registers its cleanup before the first UI action. A passing
journey ends with `App.close`: it asks the window to close, answers only OK or
Cancel on an extra dialog, waits up to 45 seconds, and kills the process only
when the wait times out. A failed journey runs the registered `App.kill`, which
terminates only the process the verifier started, by pid, at once. Cleanup
removes only the validated `modn-desktop-fixture-*` directory, unless `--keep`
is set. A failed assertion still kills the app and cleans up.

## Limits

The verifier proves the window and the listed operations on disposable
fixtures. It does not cover a real game, Windows 10 hardware or a real store
client.

The verifier drives approvals through the desktop window. Journey 7 covers the
native-code and tools-game executable cases; journey 12 covers the executable
case for the content-root game. CLI-only approval flags are outside this
skill.

The [MCP verifier](../verify-modn-mcp/SKILL.md) covers progress notifications
and cancellation separately. See [Windows desktop app](https://github.com/modn-org/modn/wiki/Windows-Desktop-App) for
user-facing limits.
