"""Priority journey: collect moves, see the files that change winner, apply them once."""

import json

import uia
from catalog_fixture import add_catalog_release
from fixtures import Fixture
from journeys_profiles import _click
from lifecycle import (
    GAME_ID,
    _app,
    _assert_clean_ui,
    _bytes_state,
    _cli,
    _cli_path,
    _content,
    _open_game,
    _packages,
    _wait_toast,
)

MODS = {"alpha-kit": "Alpha Kit", "beta-kit": "Beta Kit", "gamma-kit": "Gamma Kit"}
SHARED = "shared/main.lua"


def _order(fx, game):
    result = _cli(fx, "--game", GAME_ID, "profile", "list", "--path", game)
    uia.require(result.returncode == 0, f"CLI profile list failed: {result.stderr}")
    names = {package["id"]: package["mod_id"] for package in _packages(fx, game)}
    (profile,) = json.loads(result.stdout)["profiles"]
    return [names[member["package"]] for member in profile["packages"]]


def _shared(fx):
    return (_content(fx) / SHARED).read_text(encoding="utf-8")


def _wait_moved(session, name, place):
    session.wait_text(f"{name} is now {place} of 3. 1 file changes its winner.")


def journey_priority(runner):
    """21. Moves in the priority list change nothing until one Apply changes them all."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    game = fx.root / "game"
    game.mkdir()
    (game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")
    for mod_id, name in MODS.items():
        files = {f"Mods/{mod_id}/main.lua": "-- mod\n", f"Mods/{SHARED}": f"-- {mod_id}\n"}
        add_catalog_release(fx, GAME_ID, mod_id, "1.0.0", files, name=name)
        installed = _cli(fx, "--game", GAME_ID, "install", mod_id, "--yes", "--path", game)
        runner.check(installed.returncode == 0, f"install failed: {installed.stderr}")
    before = _bytes_state(fx, game)
    runner.check(
        _order(fx, game) == ["gamma-kit", "beta-kit", "alpha-kit"],
        f"The CLI starts with {_order(fx, game)}",
    )

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _open_game(session, "Balatro", "Home")
    _click(session, name="Profile: default", control_type="HyperlinkControl")
    _click(session, name="Move Alpha Kit up")
    session.wait_text("Alpha Kit is now 2 of 3. No file changes its winner.")
    _click(session, name="Move Alpha Kit up")
    _wait_moved(session, "Alpha Kit", 1)
    session.wait_text("Gamma Kit → Alpha Kit")
    _assert_clean_ui(runner, session, "priority-1-review")
    runner.check(_bytes_state(fx, game) == before, "The moves changed the game before Apply")

    _click(session, name="Discard moves")
    session.wait_text("The moves are discarded.")
    _click(session, name="Move Gamma Kit down")
    _wait_moved(session, "Gamma Kit", 2)
    _click(session, name="Move Alpha Kit up")
    session.wait_text("Alpha Kit is now 2 of 3. 1 file changes its winner.")
    _click(session, name="Apply order")
    _wait_toast(session, "Priority order applied", "the new order")
    runner.check(
        _order(fx, game) == ["beta-kit", "alpha-kit", "gamma-kit"],
        f"The CLI lists {_order(fx, game)}",
    )
    runner.check(_shared(fx) == "-- beta-kit\n", f"The shared file is {_shared(fx)!r}")

    (_content(fx) / SHARED).write_text("-- edited\n", encoding="utf-8", newline="\n")
    _click(session, name="Move Beta Kit down")
    session.wait_text("A mod file in the game changed since Modn wrote it.")
    _assert_clean_ui(runner, session, "priority-2-refused")
    runner.check(_shared(fx) == "-- edited\n", "A refused order changed the game")
    runner.check(
        _order(fx, game) == ["beta-kit", "alpha-kit", "gamma-kit"],
        "A refused order changed the ranks",
    )
    app.close()
