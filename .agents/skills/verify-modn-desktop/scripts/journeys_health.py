"""Health journey: the game check finds a damaged mod, repairs it and never blocks the page."""

from catalog_fixture import add_catalog_release
from fixtures import Fixture
from harness import open_page
from journeys_core import copy_diagnostics
from journeys_profiles import _answer, _click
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
    _wait_toast,
)

ONLY_LOVELY = "Game check: 1 warning"
ONE_PROBLEM = "Game check: 1 problem, 1 warning"
MISSING = "1 file is missing from the game."


def _add_mod(runner, fx, game, mod_id, name):
    files = {f"Mods/{mod_id}/{mod_id}.json": "{}", f"Mods/{mod_id}/extra.lua": "-- extra\n"}
    add_catalog_release(fx, GAME_ID, mod_id, "1.0.0", files, name=name)
    installed = _cli(fx, "--game", GAME_ID, "install", mod_id, "--yes", "--path", game)
    runner.check(installed.returncode == 0, f"install failed: {installed.stderr}")


def _repair(runner, session, fx, game, full):
    """Repair writes a missing file at once, and asks before it replaces a changed one."""
    extra = _content(fx) / "alpha-kit" / "extra.lua"
    _click(session, name="Repair Alpha Kit")
    _wait_toast(session, "Alpha Kit repaired", "the repair of a missing file")
    session.wait_control(name=ONLY_LOVELY, control_type="ButtonControl")
    runner.check(_bytes_state(fx, game) == full, "The repair did not bring the file back")

    extra.write_bytes(b"-- edited\n")
    edited = _bytes_state(fx, game)
    _click(session, name="Check again")
    session.wait_control(name="Game check: 2 warnings", control_type="ButtonControl")
    session.wait_text("1 file changed after Modn wrote it.")
    question = "Repair Alpha Kit? 1 file changed"
    _click(session, name="Repair Alpha Kit")
    _answer(runner, session, question, "No")
    runner.check(_bytes_state(fx, game) == edited, "No replaced the changed file")
    _click(session, name="Repair Alpha Kit")
    _answer(runner, session, question, "Yes")
    session.wait_control(name=ONLY_LOVELY, control_type="ButtonControl")
    runner.check(_bytes_state(fx, game) == full, "Yes did not bring the file back")
    _assert_clean_ui(runner, session, "health-2-repaired")


def journey_health(runner):
    """23. The game check names each problem and its mod, and follows each operation."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    game = fx.root / "game"
    game.mkdir()
    (game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")
    _add_mod(runner, fx, game, "alpha-kit", "Alpha Kit")
    _add_mod(runner, fx, game, "beta-kit", "Beta Kit")

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _open_game(session, "Balatro", "Home")
    press(session.wait_control(name=ONLY_LOVELY, control_type="ButtonControl"))
    session.wait_text("Lovely is missing. Mods in the Mods folder do not load.")
    runner.check(MISSING not in session.text(), "The check reports a file that is in the game")

    extra = _content(fx) / "alpha-kit" / "extra.lua"
    written = extra.read_bytes()
    full = _bytes_state(fx, game)
    extra.unlink()
    before = _bytes_state(fx, game)
    _click(session, name="Check again")
    session.wait_control(name=ONE_PROBLEM, control_type="ButtonControl")
    session.wait_text(MISSING)
    runner.check("Alpha Kit" in session.text(), "The finding does not name its mod")
    play = session.wait_control(name=f"Play {GAME_ID}", control_type="ButtonControl")
    runner.check(play.IsEnabled, "A problem blocks Play")
    runner.check(_bytes_state(fx, game) == before, "The check changed the game")
    _assert_clean_ui(runner, session, "health-1-problem")

    _toast, report = copy_diagnostics(session, fx.clipboard_file)
    codes = {finding["code"] for finding in report["findings"]}
    runner.check(
        codes == {"LOVELY_MISSING", "OWNED_FILE_MISSING"},
        f"The copied report has the findings {codes}",
    )

    _repair(runner, session, fx, game, full)
    extra.unlink()
    _click(session, name="Check again")
    session.wait_control(name=ONE_PROBLEM, control_type="ButtonControl")
    extra.write_bytes(written)
    open_page(session, "Installed")
    _click(session, name="Uninstall Beta Kit")
    _wait_toast(session, "Uninstall done", "the uninstall of another mod")
    session.wait_control(name=ONLY_LOVELY, control_type="ButtonControl")
    runner.check(MISSING not in session.text(), "The check after the operation is an old one")
    _assert_clean_ui(runner, session, "health-3-after-operation")
    app.close()
