"""The game-agnostic Desktop journeys, in run order.

Each journey builds a disposable fixture and drives one Modn window. The shared
app driver and helpers live in `harness.py`.
"""

import json
import os
import sys
import time
from pathlib import Path

import uia
from fixtures import PLAY_SOURCE, Fixture, image_pids, signed_copy, snapshot, stop_pid
from harness import BINARIES, App, cli, open_page, test_backend_state
from journeys_themes_support import press
from windows import watch_windows


def journey_detection(runner):
    """1. Startup detection, one-click registration, untouched game bytes."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    game = fx.steam_library("2379780", "Balatro", "Balatro.exe")
    before = snapshot(game)
    app = App(fx, BINARIES.cli).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    card = session.wait_control(prefix="Add Balatro at", control_type="ButtonControl")
    runner.check(snapshot(game) == before, "Detection changed the fixture game folder")
    session.activate(card)
    card = session.wait_control(prefix="Open Balatro at", control_type="ButtonControl")
    runner.check(str(game) in card.Name, "Card did not become registered")
    listed = cli(fx, "game", "list")
    runner.check(listed.returncode == 0, f"CLI game list failed: {listed.stderr}")
    runner.check("balatro" in listed.stdout.lower(), "CLI does not list the registered game")
    runner.check(snapshot(game) == before, "Registration changed the fixture game folder")
    runner.check(app.close() in (0, None), "App did not exit cleanly")
    (fx.evidence / "journey-detection.json").write_text(
        json.dumps({"game": str(game), "game_list": listed.stdout}, indent=2), encoding="utf-8")


def journey_progress(runner):
    """2. One-click install shows Cancel, then completes with an Undo toast."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    test_backend_state(fx, "complete")
    archive = fx.zip("slow.zip", {"addons/demo.lua": "return {}"})
    app = App(fx, BINARIES.test_backend).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    card = session.wait_cards("Open Fixture at")
    session.activate(card)
    open_page(session, "Installed")
    session.click(prefix="Install a local archive in")
    dialog = uia.dialog_for(session)
    uia.set_file_dialog(dialog, archive, session)
    session.wait_for(lambda s: s.find_all(prefix="Cancel"), "Cancel affordance", timeout=40)
    runner.check(True, "Install button became Cancel")
    session.wait_text("Install done", timeout=60)
    runner.check((fx.state / "write.json").exists(), "Backend did not record the write")
    runner.check(session.exists("Undo"), "Undo action is missing from the toast")
    app.close()


def journey_cancel(runner):
    """3. Cancel before the commit leaves the fixture unchanged."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    test_backend_state(fx, "complete")
    archive = fx.zip("hang-before-commit.zip", {"addons/demo.lua": "return {}"})
    before = snapshot(fx.state)
    before_game = snapshot(fx.state / "game")
    app = App(fx, BINARIES.test_backend).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    session.activate(session.wait_cards("Open Fixture at"))
    open_page(session, "Installed")
    session.click(prefix="Install a local archive in")
    uia.set_file_dialog(uia.dialog_for(session), archive, session)
    session.wait_for(lambda s: s.find_all(prefix="Cancel"), "Cancel affordance", timeout=40)
    session.click(prefix="Cancel")
    session.wait_text("Cancelled. Nothing changed.", timeout=60)
    runner.check(not (fx.state / "write.json").exists(), "Cancel wrote to the fixture state")
    runner.check(snapshot(fx.state / "game") == before_game, "Cancel changed the fixture game")
    runner.check(
        set(snapshot(fx.state)) - set(before) <= {"last-args.json", "child-pid"},
        "Cancel added manager state",
    )
    app.close()


def journey_finishing(runner):
    """4. The commit phase shows Finishing, disables the button and refuses close."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    test_backend_state(fx, "complete")
    archive = fx.zip("hang-after-commit.zip", {"addons/demo.lua": "return {}"})
    app = App(fx, BINARIES.test_backend).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    session.activate(session.wait_cards("Open Fixture at"))
    open_page(session, "Installed")
    session.click(prefix="Install a local archive in")
    uia.set_file_dialog(uia.dialog_for(session), archive, session)
    session.wait_for(lambda s: s.find_all(prefix="Cancel"), "Cancel affordance", timeout=40)
    session.wait_for(
        lambda s: [c for c in s.find_all(prefix="Finishing") if not c.IsEnabled],
        "disabled commit-phase button",
        timeout=40,
    )
    runner.check(True, "Button is disabled during the commit phase")
    session.request_close()
    dialog = uia.dialog_for(session, timeout=15)
    runner.check(dialog.Name == "Modn", f"Close dialog has an unexpected title: {dialog.Name!r}")
    dialogs = uia.titled_windows(session)
    runner.check(
        len(dialogs) == 1,
        f"One close request opened {len(dialogs)} dialogs: {[d.Name for d in dialogs]}",
    )
    text = uia.dialog_text(dialog)
    runner.check(
        "Modn is still working. Wait for the operation to finish." in text.splitlines(),
        f"Close was not refused with the expected text: {text!r}",
    )
    uia.dismiss(dialog, session)
    session.wait_for(
        lambda s: not uia.titled_windows(s),
        "every close dialog dismissed",
        timeout=10,
    )
    runner.check(not uia.titled_windows(session), "A titled window outlived the dialog")
    runner.check(app.process.poll() is None, "The window closed during the write")
    session.wait_for(lambda s: (fx.state / "write.json").exists(), "completed write", timeout=60)
    session.wait_text("Install done", timeout=60)
    runner.check(session.exists("Undo"), "Undo action is missing from the toast")
    app.close()


def journey_blocked(runner):
    """6. A blocked plan shows its reason and opens no confirmation."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    test_backend_state(fx, "complete")
    archive = fx.zip("refuse.zip", {"addons/demo.lua": "return {}"})
    app = App(fx, BINARIES.test_backend).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    session.activate(session.wait_cards("Open Fixture at"))
    open_page(session, "Installed")
    session.click(prefix="Install a local archive in")
    uia.set_file_dialog(uia.dialog_for(session), archive, session)
    session.wait_for(
        lambda s: [c for c in s.find_all(control_type="ButtonControl") if not c.IsEnabled and c.Name and "blocked" in c.Name.lower()],
        "blocked plan reason",
        timeout=60,
    )
    blocked = [c for c in session.find_all(control_type="ButtonControl") if c.Name and "blocked" in c.Name.lower()]
    runner.check(len(blocked) == 1, "Blocked reason is not shown once")
    runner.check(
        blocked[0].Name == "Modn blocked this operation. Open details for the reason.",
        f"Unexpected blocked reason: {blocked[0].Name!r}",
    )
    runner.check(not blocked[0].IsEnabled, "Blocked button is still enabled")
    extra = [
        (w.Name, w.ClassName, w.ControlTypeName, w.AutomationId, str(w.BoundingRectangle))
        for w in session.extra_windows()
        if w.Name.strip()
    ]
    runner.check(not extra, f"A dialog opened for a blocked plan: {extra}")
    tree = session.snapshot("blocked")
    for text in [
        "fixture secret refusal text",
        "fixture stderr noise",
        "fixture refusal",
        "invalid fixture response",
    ]:
        runner.check(text not in tree, f"Backend text leaked into the UI: {text}")
    app.close()


SCAN_BUTTON = "Scan this PC for supported games"
BACKEND_NOISE = ("invalid fixture response", "fixture refusal")
DIAGNOSTICS_COPIED = "Diagnostics copied."
DIAGNOSTICS_ERROR = "Something went wrong"
DIAGNOSTICS_CLIPBOARD_FAILED = "Modn could not copy diagnostics to the clipboard."
REPORT_KEYS = ("scan", "diagnostics", "created_directories")
TOAST_SECONDS = 15.0
PLAY_WINDOW_WATCH_SECONDS = 1.5


def diagnostics_copied(toast):
    """True when the Copy diagnostics toast reports success."""
    return DIAGNOSTICS_COPIED in (toast or "")


def diagnostics_report(text):
    """Returns the doctor report in `text`, or None when `text` is not one.

    The report file must hold the pretty-printed doctor JSON. A JSON object
    with the report's keys proves the Rust write; any other text does not.
    """
    try:
        value = json.loads(text or "")
    except (TypeError, ValueError):
        return None
    if not isinstance(value, dict):
        return None
    if any(key not in value for key in REPORT_KEYS):
        return None
    return value


def same_path(left, right):
    """True when two Windows paths name one location.

    The CLI reports a verbatim path such as `\\\\?\\C:\\game` while the fixture
    holds `C:\\game`; the prefix and the letter case do not change the target.
    """
    def normalized(value):
        text = os.path.normcase(os.path.abspath(str(value)))
        return text[4:] if text.startswith("\\\\?\\") else text

    return normalized(left) == normalized(right)


def wait_toast(session, clock=time.monotonic, sleep=time.sleep, timeout=TOAST_SECONDS):
    """Returns the first Copy diagnostics toast line, or raises `uia.Failure`."""
    deadline = clock() + timeout
    while clock() < deadline:
        for line in session.text().splitlines():
            if (
                DIAGNOSTICS_COPIED in line
                or DIAGNOSTICS_ERROR in line
                or DIAGNOSTICS_CLIPBOARD_FAILED in line
            ):
                return line
        sleep(0.05)
    raise uia.Failure(f"Copy diagnostics showed no toast within {timeout} seconds")


def copy_diagnostics(
    session, report_file, clock=time.monotonic, sleep=time.sleep
):
    """Activates Copy diagnostics once and returns the toast and file report.

    The activation uses UI Automation patterns, so it needs no foreground and
    changes no focus. The app writes the report to `report_file`; the verifier
    never reads or writes the system clipboard. After the success toast, the
    file is polled until it holds the doctor report, within the toast timeout.
    Raises `uia.Failure` when the toast reports an error or clipboard failure,
    or when the file does not hold the doctor report.
    """
    session.activate(session.find(name="Copy diagnostics"))
    toast = wait_toast(session, clock=clock, sleep=sleep)
    if not diagnostics_copied(toast):
        raise uia.Failure(f"Copy diagnostics reported: {toast}")
    deadline = clock() + TOAST_SECONDS
    while clock() < deadline:
        try:
            text = Path(report_file).read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            text = None
        if text is not None:
            report = diagnostics_report(text)
            if report is not None:
                return toast, report
        sleep(0.05)
    raise uia.Failure(
        f"Copy diagnostics did not write a doctor report to {report_file} "
        f"within {TOAST_SECONDS} seconds"
    )


def _scan(session):
    """Waits for the rendered Scan button, then clicks it once."""
    session.wait_for(
        lambda s: s.find_all(name=SCAN_BUTTON, control_type="ButtonControl"),
        "Scan button",
    )
    session.wait_for(
        lambda s: [c for c in s.find_all(name=SCAN_BUTTON) if c.IsEnabled],
        "enabled Scan button",
    )
    session.click(name=SCAN_BUTTON)


def _assert_no_noise(runner, session, needle, seconds=3):
    """Polls the whole owned window tree, including toasts and dialogs."""
    leaked = []
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        tree = session.tree_text()
        if needle in tree:
            leaked.append(tree)
        time.sleep(0.2)
    runner.check(not leaked, f"Backend text leaked into the UI: {needle}")


LOG_FIELDS = ("time", "source", "code", "operation", "details")


def log_entries(state):
    """Returns the JSON-line entries of `log.txt` in the manager profile.

    A missing file is an empty log. A line that is not a JSON object with every
    field of the diagnostics log contract raises `uia.Failure`.
    """
    try:
        text = (Path(state) / "log.txt").read_text(encoding="utf-8")
    except FileNotFoundError:
        return []
    entries = []
    for line in text.splitlines():
        try:
            entry = json.loads(line)
        except json.JSONDecodeError as error:
            raise uia.Failure(f"log.txt holds a line that is not JSON: {line!r}") from error
        if not isinstance(entry, dict) or any(
            not isinstance(entry.get(field), str) for field in LOG_FIELDS
        ):
            raise uia.Failure(f"log.txt holds a malformed entry: {line!r}")
        entries.append(entry)
    return entries


def journey_no_cli_output(runner):
    """8. Backend stdout and stderr noise never reach the UI tree."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    test_backend_state(fx, "invalid-json")
    app = App(fx, BINARIES.test_backend).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _scan(session)
    _assert_no_noise(runner, session, "invalid fixture response")
    session.snapshot("stdout-noise")
    (fx.state / "mode").write_text("failure", encoding="utf-8")
    _scan(session)
    _assert_no_noise(runner, session, "fixture refusal")
    session.snapshot("stderr-noise")
    runner.check(session.window is not None, "Window disappeared during backend failure")
    tree = session.tree_text()
    for needle in BACKEND_NOISE:
        runner.check(needle not in tree, f"Backend text leaked into the UI: {needle}")
    app.close()
    entries = log_entries(fx.state)
    details = [entry["details"] for entry in entries]
    runner.check(
        bool(entries)
        and all(
            entry["source"] == "desktop" and entry["code"] and entry["operation"] == "game"
            for entry in entries
        ),
        f"log.txt does not hold the failed scans: {entries}",
    )
    runner.check(
        any("invalid JSON" in text for text in details)
        and any(
            text.startswith("Backend refused") and "fixture refusal" in text
            for text in details
        ),
        f"log.txt does not hold the details the window hides: {details}",
    )
    (fx.evidence / "journey-no-cli-output-log.json").write_text(
        json.dumps(entries, indent=2), encoding="utf-8"
    )


def journey_play(runner):
    """9. Play starts the fixture executable, and details expose plan and history."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    game = fx.root / "game"
    game.mkdir(parents=True, exist_ok=True)
    exe = signed_copy(game / "Balatro.exe", PLAY_SOURCE)
    result = cli(fx, "game", "add", "balatro", "--path", game)
    runner.check(result.returncode == 0, f"game add failed: {result.stderr}")
    before = snapshot(game)
    app = App(fx, BINARIES.cli).launch()
    runner.cleanup.append(app.kill)
    started = []
    try:
        session = app.session
        session.activate(session.wait_cards("Open Balatro at"))
        session.wait_for(lambda s: s.find_all(name="Play balatro"), "Play button")
        clicked = time.monotonic()
        session.click(name="Play balatro")
        deadline = clicked + 60
        while time.monotonic() < deadline and not started:
            started = image_pids(exe)
            if not started:
                time.sleep(0.05)
        seen_after = time.monotonic() - clicked
        (fx.evidence / "journey-play.json").write_text(
            json.dumps(
                {
                    "image": str(exe),
                    "started_pids": started,
                    "first_seen_seconds": round(seen_after, 2),
                    "ui_text_tail": session.text()[-2000:],
                },
                indent=2,
            ),
            encoding="utf-8",
        )
        runner.check(bool(started), f"Play did not start {exe}")
        shown = watch_windows(started, PLAY_WINDOW_WATCH_SECONDS)
        runner.check(not shown, f"The play fixture showed a window or dialog: {shown}")
        for pid in started:
            stop_pid(pid)
        deadline = time.monotonic() + 15
        remaining = image_pids(exe)
        while time.monotonic() < deadline and remaining:
            time.sleep(0.2)
            remaining = image_pids(exe)
        runner.check(not remaining, f"Play process outlived its stop: {remaining}")
        runner.check(snapshot(game) == before, "Play changed the fixture game folder")
        (fx.evidence / "journey-play.json").write_text(
            json.dumps(
                {
                    "image": str(exe),
                    "started_pids": started,
                    "first_seen_seconds": round(seen_after, 2),
                    "fixture_windows": shown,
                    "stopped_pids": started,
                    "remaining_pids": remaining,
                    "snapshot_unchanged": snapshot(game) == before,
                },
                indent=2,
            ),
            encoding="utf-8",
        )
        open_page(session, "Browse")
        session.activate(session.wait_control(prefix="Open details for", control_type="HyperlinkControl"))
        press(session.wait_control(name="More actions", control_type="ButtonControl"))
        session.wait_for(lambda s: s.find_all(name="Copy diagnostics"), "the menu of the mod page")
        runner.check(session.exists(name="Operation history"), "History section is missing")
        fx.clipboard_file.unlink(missing_ok=True)
        toast, report = copy_diagnostics(session, fx.clipboard_file)
        installation = report.get("scan", {}).get("installation")
        runner.check(
            isinstance(installation, str) and same_path(installation, game),
            f"Doctor report names {installation!r}, not {game}",
        )
        fx.open_file.unlink(missing_ok=True)
        press(session.find(name="More actions"))
        session.activate(session.wait_control(name="Open log folder"))
        session.wait_for(lambda s: fx.open_file.exists(), "Open log folder request")
        opened = fx.open_file.read_text(encoding="utf-8")
        runner.check(
            same_path(opened, fx.state),
            f"Open log folder opened {opened!r}, not {fx.state}",
        )
        (fx.evidence / "diagnostics.json").write_text(
            json.dumps(
                {
                    "toast": toast,
                    "report_keys": sorted(report),
                    "installation": installation,
                    "opened_log_folder": opened,
                },
                indent=2,
            ),
            encoding="utf-8",
        )
        app.close()
    finally:
        for pid in image_pids(exe):
            stop_pid(pid)
