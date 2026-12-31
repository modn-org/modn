"""Browse journey: the Home rows, 1,000 mods, tags, paging, and two times."""

import json
import time

import uia
from fixtures import Fixture, write
from harness import open_page
from lifecycle import GAME_ID, _app, _assert_clean_ui, _cli, _cli_path, _open_game

MODS = 1000
PAGE = 30
DATED = 20
SLOWEST = 5.0


def _publish(bucket):
    """Writes the manifests only: this journey installs nothing."""
    folder = bucket / "mods" / GAME_ID
    for index in range(MODS):
        mod_id = f"mod-{index:04}"
        tags = [tag for tag, step in (("ui", 2), ("qol", 3)) if index % step == 0]
        record = {
            "schema_version": 2,
            "id": mod_id,
            "game": GAME_ID,
            "name": f"Mod {index:04}",
            "version": "1.0.0",
            "archive_format": "zip",
            "blake3": f"{index:064x}",
            "sources": [{"kind": "https", "url": f"https://fixture.invalid/{mod_id}.zip"}],
            "tags": tags,
        }
        if index < DATED:
            record["released_on"] = f"2026-01-{index + 1:02}"
            record["dependencies"] = ["mod-0999"]
        write(folder / f"{mod_id}.json", json.dumps(record))


def _count(first, last, total):
    return f"Showing {first}–{last} of {total} mods"


def _timed(session, action, text):
    """Seconds until the window shows `text`, with the time UI Automation needs."""
    started = time.perf_counter()
    action()
    while not session.exists(name=text):
        if time.perf_counter() - started > 60:
            raise uia.Failure(f"Timed out waiting for {text}")
    return round(time.perf_counter() - started, 2)


def _tag(session, name):
    return session.wait_control(prefix=f"{name} ", control_type="CheckBoxControl")


def _link(session, name):
    session.activate(session.wait_control(name=name, control_type="HyperlinkControl"))


def _enabled(session, name):
    return any(button.IsEnabled for button in session.find_all(name=name))


def _check_rows(runner, session, every):
    session.wait_control(name="View all: Recently updated", control_type="HyperlinkControl")
    session.wait_control(name="View all: Most required by other mods")
    runner.check(
        not session.exists(name="View all: Featured"),
        "Home shows a Featured row without a featured collection",
    )
    earlier, more = "Earlier mods: Recently updated", "More mods: Recently updated"
    runner.check(not _enabled(session, earlier), "The row starts with an earlier part")
    session.click(name=more)
    session.wait_for(lambda s: _enabled(s, earlier), "the next part of the row")
    _assert_clean_ui(runner, session, "browse-0-home-rows")
    _link(session, "View all: Recently updated")
    session.wait_control(name=_count(1, PAGE, every))
    newest = session.find_all(prefix="Open details for ", control_type="HyperlinkControl")[0]
    runner.check(
        newest.Name == f"Open details for Mod {DATED - 1:04}",
        f"View all does not start with the newest mod: {newest.Name}",
    )
    open_page(session, "Home")


def journey_browse(runner):
    """18. The Home rows, then 1,000 mods: tags, paging, the way back and both times."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    _publish(fx.main_bucket())
    game = fx.root / "game"
    game.mkdir()
    (game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")

    def listed(*tags):
        result = _cli(fx, "--game", GAME_ID, "browse", "--path", game, *tags)
        return json.loads(result.stdout)["total"]

    every, ui, both = listed(), listed("--tag=ui"), listed("--tag=ui", "--tag=qol")
    runner.check(every > ui > both > 2 * PAGE, f"The fixture lists {every}, {ui}, {both} mods")

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _open_game(session, "Balatro", "Home")
    _check_rows(runner, session, every)
    page = _timed(session, lambda: _link(session, "Browse"), _count(1, PAGE, every))
    runner.measure("first page", page)
    rows = session.find_all(prefix="Open details for ", control_type="HyperlinkControl")
    runner.check(len(rows) == PAGE, f"The first page has {len(rows)} mods, not {PAGE}")

    changed = _timed(
        session, lambda: session.activate(_tag(session, "ui")), _count(1, PAGE, ui)
    )
    runner.measure("filter change", changed)
    runner.check(
        max(page, changed) < SLOWEST,
        f"The first page took {page} s and a filter change {changed} s",
    )

    session.activate(_tag(session, "qol"))
    session.wait_control(name=_count(1, PAGE, both))
    runner.check(
        session.exists(name="Install Mod 0006") and not session.exists(name="Install Mod 0002"),
        "Two tags do not list only the mods that have both",
    )
    _link(session, "Next page")
    session.wait_control(name=_count(PAGE + 1, 2 * PAGE, both))
    _link(session, "Open details for Mod 0186")
    _link(session, f"Back to the {GAME_ID} library")
    session.wait_control(name=_count(PAGE + 1, 2 * PAGE, both))
    _assert_clean_ui(runner, session, "browse-1-second-page")

    search = session.wait_control(name="Search mods", control_type="EditControl")
    session.set_text(search, "no such mod")
    session.wait_control(name="No mods match your search")
    open_page(session, "Browse")
    session.wait_control(name=_count(1, PAGE, every))
    app.close()
