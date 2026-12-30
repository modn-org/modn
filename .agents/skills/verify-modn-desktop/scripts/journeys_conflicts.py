"""Conflicts journey: see who wins each shared file, and repair a wrong winner."""

import json

import uia
from catalog_fixture import add_catalog_release
from fixtures import Fixture
from harness import open_page
from journeys_profiles import _click
from journeys_themes_support import press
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
    open_tab,
)

SHARED = {"alpha-kit": ["one"], "beta-kit": ["one", "two"], "gamma-kit": ["two"]}
NAMES = {"alpha-kit": "Alpha Kit", "beta-kit": "Beta Kit", "gamma-kit": "Gamma Kit"}


def _package(fx, game, mod_id):
    return next(item["id"] for item in _packages(fx, game) if item["mod_id"] == mod_id)


def _first(runner, fx, game, mod_id):
    """Ranks one mod first and leaves the game files as they are."""
    package = _package(fx, game, mod_id)
    ranked = _cli(
        fx, "--game", GAME_ID, "profile", "priority", package, "--rank", "1", "--path", game
    )
    runner.check(ranked.returncode == 0, f"profile priority failed: {ranked.stderr}")


def _consistent(fx, game):
    result = _cli(fx, "--game", GAME_ID, "conflicts", "--path", game)
    uia.require(result.returncode == 0, f"CLI conflicts failed: {result.stderr}")
    return [item["consistent"] for item in json.loads(result.stdout)["conflicts"]]


def _shared(fx, name):
    return (_content(fx) / "shared" / f"{name}.lua").read_text(encoding="utf-8")


def _pair(session, label):
    return session.wait_control(prefix=label, control_type="ButtonControl")


def journey_conflicts(runner):
    """22. The conflict list names each winner, and Repair writes the files that it names."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    game = fx.root / "game"
    game.mkdir()
    (game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")
    for mod_id, shared in SHARED.items():
        files = {f"Mods/shared/{name}.lua": f"-- {mod_id}\n" for name in shared}
        files[f"Mods/shared/{mod_id}.json"] = "{}"
        add_catalog_release(fx, GAME_ID, mod_id, "1.0.0", files, name=NAMES[mod_id])
        installed = _cli(fx, "--game", GAME_ID, "install", mod_id, "--yes", "--path", game)
        runner.check(installed.returncode == 0, f"install failed: {installed.stderr}")

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _open_game(session, "Balatro", "Home")
    _click(session, name="Profile: default", control_type="HyperlinkControl")
    session.wait_text("2 files are in more than one mod.")
    _pair(session, "Beta Kit wins over Alpha Kit · 1 file")
    _pair(session, "Gamma Kit wins over Beta Kit · 1 file")
    session.wait_text("Wins 1 file · Loses 1 file")
    runner.check(
        not session.exists(name="Repair", control_type="ButtonControl"),
        "Repair shows although each file is from its winner",
    )

    _first(runner, fx, game, "alpha-kit")
    before = _bytes_state(fx, game)
    runner.check(_consistent(fx, game) == [False, True], "The CLI does not report the wrong winner")
    open_page(session, "Home")
    open_page(session, "Profiles")
    session.wait_text("1 file in the game is not from the mod that wins it.")
    press(_pair(session, "Alpha Kit wins over Beta Kit · 1 file"))
    session.wait_text("The game has the file of Beta Kit")
    _assert_clean_ui(runner, session, "conflicts-1-wrong")
    runner.check(_bytes_state(fx, game) == before, "The report changed the game")
    _click(session, name="Repair")
    _wait_toast(session, "Files repaired", "the repair")
    runner.check(_shared(fx, "one") == "-- alpha-kit\n", f"The file is {_shared(fx, 'one')!r}")
    runner.check(_shared(fx, "two") == "-- gamma-kit\n", "The repair changed another file")
    runner.check(_consistent(fx, game) == [True, True], "The CLI still reports a wrong winner")
    session.wait_for(
        lambda _: not session.exists(name="Repair", control_type="ButtonControl"),
        "Repair goes away",
    )

    open_page(session, "Installed")
    _click(session, name="Open details for Beta Kit", control_type="HyperlinkControl")
    open_tab(session, "Files")
    _pair(session, "Loses to Alpha Kit · 1 file")
    _pair(session, "Loses to Gamma Kit · 1 file")
    _assert_clean_ui(runner, session, "conflicts-2-mod-page")

    _first(runner, fx, game, "beta-kit")
    (_content(fx) / "shared" / "one.lua").write_text("-- edited\n", encoding="utf-8", newline="\n")
    _click(session, name="Change the priority order", control_type="HyperlinkControl")
    session.wait_text("2 files in the game are not from the mod that wins them.")
    _click(session, name="Repair")
    session.wait_text("A file in the game is not the one that Modn expects.")
    runner.check(_shared(fx, "one") == "-- edited\n", "A refused repair changed the edited file")
    runner.check(_shared(fx, "two") == "-- gamma-kit\n", "A refused repair changed a file")
    app.close()
