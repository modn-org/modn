"""Profiles journey: create, review, switch, switch back, enable, disable and delete."""

import json
import time

import uia
from fixtures import Fixture
from harness import open_page
from journeys_pages import _publish
from journeys_remove import _check_dialog_closed
from lifecycle import (
    GAME_ID,
    _app,
    _assert_clean_ui,
    _bytes_state,
    _cli,
    _cli_path,
    _open_game,
    _packages,
    _wait_toast,
)

PROFILE = "Clean run"


def _enabled(fx, game):
    return sorted(package["mod_id"] for package in _packages(fx, game) if package["enabled"])


def _profiles(fx, game):
    result = _cli(fx, "--game", GAME_ID, "profile", "list", "--path", game)
    uia.require(result.returncode == 0, f"CLI profile list failed: {result.stderr}")
    return {item["name"]: item["active"] for item in json.loads(result.stdout)["profiles"]}


def _click(session, name, control_type="ButtonControl"):
    session.activate(session.wait_control(name=name, control_type=control_type))


def _active_link(session, name):
    session.wait_control(name=f"Profile: {name}", control_type="HyperlinkControl")


def _answer(runner, session, question, answer):
    dialog = uia.dialog_for(session)
    time.sleep(0.5)
    text = uia.dialog_text(dialog)
    runner.check(question in text, f"The dialog says {text!r}")
    uia.answer_dialog(dialog, session, answer)
    _check_dialog_closed(runner, session)


def _delete(runner, session, answer):
    _click(session, name=f"Delete the profile {PROFILE}")
    _answer(runner, session, f"Delete the profile {PROFILE}?", answer)


def _disable_without_archive(runner, session, fx, game):
    """Modn asks before it turns off a mod that it cannot turn on again."""
    archives = list((fx.root / "cache").glob(f"{GAME_ID}#beta-kit#*"))
    runner.check(len(archives) == 1, f"The cache holds {archives}")
    archives[0].unlink()
    open_page(session, "Installed")
    _click(session, name="Open details for Beta Kit", control_type="HyperlinkControl")
    question = "Modn has no copy of its archive"
    _click(session, name="Disable Beta Kit")
    _answer(runner, session, question, "No")
    runner.check(_enabled(fx, game) == ["alpha-kit", "beta-kit"], "No turned the mod off")
    _click(session, name="Disable Beta Kit")
    _answer(runner, session, question, "Yes")
    session.wait_text("Installed 1.0.0 · Disabled")
    runner.check(_enabled(fx, game) == ["alpha-kit"], "Yes left the mod on")


def _switch(runner, session, fx, game, full):
    _click(session, name=f"Switch to {PROFILE}…")
    session.wait_text("Turns off 2 mods: Alpha Kit, Beta Kit")
    session.wait_text("The switch removes 2 files.")
    _assert_clean_ui(runner, session, "profiles-1-review")
    runner.check(_bytes_state(fx, game) == full, "The review changed the game")
    _click(session, name=f"Switch to {PROFILE}")
    _wait_toast(session, f"Switched to {PROFILE}", "the switch")
    _active_link(session, PROFILE)
    runner.check(_profiles(fx, game)[PROFILE], "The CLI does not list the new profile as active")
    runner.check(_enabled(fx, game) == [], f"The empty profile uses {_enabled(fx, game)}")


def journey_profiles(runner):
    """20. A profile switch shows its plan first, and the way back restores every file."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    game = fx.root / "game"
    game.mkdir()
    (game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")
    _publish(fx, "alpha-kit", "Alpha Kit")
    _publish(fx, "beta-kit", "Beta Kit")
    for mod_id in ("alpha-kit", "beta-kit"):
        installed = _cli(fx, "--game", GAME_ID, "install", mod_id, "--yes", "--path", game)
        runner.check(installed.returncode == 0, f"install failed: {installed.stderr}")
    full = _bytes_state(fx, game)

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _open_game(session, "Balatro", "Home")
    _click(session, name="Profile: default", control_type="HyperlinkControl")
    session.set_text(session.wait_control(name="Name", control_type="EditControl"), PROFILE)
    session.activate(session.wait_control(name="No mods", control_type="RadioButtonControl"))
    _click(session, name="Create profile")
    _wait_toast(session, f"Profile {PROFILE} created", "the new profile")
    runner.check(
        _profiles(fx, game) == {"default": True, PROFILE: False},
        f"The CLI lists {_profiles(fx, game)}",
    )

    _switch(runner, session, fx, game, full)
    _click(session, name="Switch back")
    _wait_toast(session, "Switched to default", "the way back")
    _active_link(session, "default")
    runner.check(_bytes_state(fx, game) == full, "The way back did not restore every file")

    open_page(session, "Installed")
    _click(session, name="Open details for Beta Kit", control_type="HyperlinkControl")
    _click(session, name="Disable Beta Kit")
    session.wait_text("Installed 1.0.0 · Disabled")
    runner.check(_enabled(fx, game) == ["alpha-kit"], f"The CLI enables {_enabled(fx, game)}")
    _click(session, name=f"Back to the {GAME_ID} library", control_type="HyperlinkControl")
    session.wait_text("Installed · Disabled")
    _assert_clean_ui(runner, session, "profiles-2-disabled")
    _click(session, name="Enable Beta Kit")
    _wait_toast(session, "Beta Kit enabled", "the enabled mod")
    runner.check(_bytes_state(fx, game) == full, "Enable did not restore every file")

    open_page(session, "Profiles")
    _delete(runner, session, "No")
    runner.check(PROFILE in _profiles(fx, game), "No deleted the profile")
    _delete(runner, session, "Yes")
    _wait_toast(session, f"Profile {PROFILE} deleted", "the deleted profile")
    runner.check(_profiles(fx, game) == {"default": True}, "The CLI still lists the profile")
    runner.check(_bytes_state(fx, game) == full, "Deleting a profile changed the game")
    _disable_without_archive(runner, session, fx, game)
    app.close()
