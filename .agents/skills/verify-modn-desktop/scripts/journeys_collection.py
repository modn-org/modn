"""Collection journey: the page of one collection, one install, one undo, the way to its mods."""

import json

from fixtures import Fixture, write
from journeys_pages import _publish
from lifecycle import (
    GAME_ID,
    _app,
    _assert_clean_ui,
    _bytes_state,
    _cli,
    _cli_path,
    _history,
    _open_game,
    _packages,
    _toast_undo,
    _wait_toast,
)

COLLECTION = "Starter Kit"


def _write_collection(bucket):
    record = {
        "schema_version": 1,
        "id": "starter",
        "game": GAME_ID,
        "name": COLLECTION,
        "summary": "Two mods and a retired one.",
        "mods": ["alpha-kit", "beta-kit", "retired-kit"],
    }
    write(bucket / "collections" / GAME_ID / "starter.json", json.dumps(record))


def _link(session, name):
    session.activate(session.wait_control(name=name, control_type="HyperlinkControl"))


def journey_collection(runner):
    """19. A collection page installs the missing mods as one stack with one undo."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    bucket = fx.main_bucket()
    game = fx.root / "game"
    game.mkdir()
    (game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")
    _publish(fx, "alpha-kit", "Alpha Kit")
    _publish(fx, "beta-kit", "Beta Kit", dependencies=["alpha-kit"])
    _write_collection(bucket)
    before = _bytes_state(fx, game)

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _open_game(session, "Balatro", "Collections")
    _link(session, COLLECTION)
    session.wait_control(name="0 of 3 installed · 1 unavailable")
    text = session.text()
    wanted = (
        "3 mods from the bucket main",
        "The bucket main does not publish this mod.",
        "Unavailable",
    )
    missing = [part for part in wanted if part not in text]
    runner.check(not missing, f"The collection page does not show {missing}")
    _assert_clean_ui(runner, session, "collection-1-page")

    session.click(name="Install all mods of this collection")
    _wait_toast(session, "Install done", "the collection install")
    session.wait_control(name="2 of 3 installed · 1 unavailable")
    installed = sorted(package.get("mod_id") for package in _packages(fx, game))
    runner.check(installed == ["alpha-kit", "beta-kit"], f"The CLI lists {installed}")
    runner.check(len(_history(fx, game)) == 1, "The collection is not one operation")

    _toast_undo(session)
    _wait_toast(session, "Undo done", "the undo of the collection")
    session.wait_control(name="0 of 3 installed · 1 unavailable")
    runner.check(not _packages(fx, game), "One undo left a mod of the collection")
    runner.check(_bytes_state(fx, game) == before, "The undo did not restore the original bytes")

    _link(session, "Open details for Alpha Kit")
    session.wait_control(name="Required by (1)")
    session.wait_control(name="Beta Kit", control_type="HyperlinkControl")
    session.wait_control(name="In these collections (1)")
    _assert_clean_ui(runner, session, "collection-2-mod")
    _link(session, COLLECTION)
    session.wait_control(name="0 of 3 installed · 1 unavailable")
    app.close()
