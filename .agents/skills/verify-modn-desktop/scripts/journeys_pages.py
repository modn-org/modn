"""Game page journey: the banner, the pages and the smallest window."""

import ctypes
import json
from ctypes import wintypes

import uiautomation as automation
from catalog_fixture import add_catalog_release
from fixtures import Fixture, write
from harness import open_page
from lifecycle import (
    GAME_ID,
    _app,
    _assert_clean_ui,
    _cli,
    _cli_path,
    _open_game,
    _packages,
    _wait_toast,
    open_tab,
)

PAGES = ("Home", "Browse", "Installed", "Collections", "Profiles")
BANNER = ("Play balatro", "Recent")
INSTALLED_ACTIONS = (f"Install a local archive in {GAME_ID}", f"Import a pack lockfile into {GAME_ID}")
SMALLEST = (980, 720)
HOMEPAGE = "https://fixture.invalid/alpha-kit"


def _current_pages(session):
    links = session.find_all(control_type="HyperlinkControl")
    return [
        link.Name
        for link in links
        if "current=page"
        in (link.GetPropertyValue(automation.PropertyId.AriaPropertiesProperty) or "")
    ]


def _content_size(handle):
    box = wintypes.RECT()
    ctypes.windll.user32.GetClientRect(handle, ctypes.byref(box))
    return box.right, box.bottom


def _shrink(session):
    """Gives the window the `minWidth` and `minHeight` of tauri.conf.json.

    MoveWindow can make the window smaller than a user can.
    """
    handle = session.window.NativeWindowHandle
    scale = ctypes.windll.user32.GetDpiForWindow(handle) / 96
    wanted = tuple(round(side * scale) for side in SMALLEST)
    box = session.window.BoundingRectangle
    frame = [
        outer - inner
        for outer, inner in zip((box.width(), box.height()), _content_size(handle), strict=True)
    ]
    ctypes.windll.user32.MoveWindow(
        handle, 40, 40, wanted[0] + frame[0], wanted[1] + frame[1], True
    )
    session.wait_for(lambda _: _content_size(handle) == wanted, "the smallest window")


def _outside(session, name, control_type):
    window = session.window.BoundingRectangle
    controls = session.find_all(name=name, control_type=control_type)
    if not controls:
        return f"{name}: missing"
    box = controls[0].BoundingRectangle
    if box.width() <= 0 or box.left < window.left or box.right > window.right:
        return f"{name}: {box} outside {window}"
    return None


def _check_smallest(runner, session):
    _shrink(session)
    for page in PAGES:
        open_page(session, page)
        wanted = [(name, "HyperlinkControl") for name in PAGES]
        wanted += [(name, "ButtonControl") for name in BANNER]
        if page == "Installed":
            wanted += [(name, "ButtonControl") for name in INSTALLED_ACTIONS]
            wanted.append(("Search mods", "EditControl"))
        problems = [found for name, kind in wanted if (found := _outside(session, name, kind))]
        runner.check(not problems, f"{page} does not fit the smallest window: {problems}")
        _assert_clean_ui(runner, session, f"pages-small-{page.lower()}")


def _publish(fx, mod_id, name, **facts):
    release = add_catalog_release(
        fx, GAME_ID, mod_id, "1.0.0", {f"Mods/{mod_id}/main.lua": "-- mod\n"}, name=name
    )
    record = json.loads(release.manifest.read_text(encoding="utf-8"))
    write(release.manifest, json.dumps({**record, **facts}))


def _check_mod_page(runner, session, fx):
    session.wait_for(lambda s: "Installed 1.0.0" in s.text(), "the state in the install bar")
    text = session.text()
    missing = [fact for fact in ("Ana Fixture", "main", "A short summary.") if fact not in text]
    runner.check(not missing, f"The mod page does not show {missing}")
    fx.open_file.unlink(missing_ok=True)
    session.activate(session.wait_control(prefix=f"Open the homepage {HOMEPAGE}"))
    session.wait_for(lambda _: fx.open_file.exists(), "the homepage request")
    opened = fx.open_file.read_text(encoding="utf-8")
    runner.check(opened == HOMEPAGE, f"The homepage button opened {opened!r}")
    _assert_clean_ui(runner, session, "pages-0-mod")


def _check_tabs(runner, session):
    """Beta Kit requires Alpha Kit, which is installed."""
    session.wait_for(lambda s: "Not installed" in s.text(), "the page of Beta Kit")
    open_tab(session, "Requirements (1)")
    session.wait_control(name="Alpha Kit", control_type="HyperlinkControl")
    text = session.text()
    missing = [part for part in ("Version >=1.0.0", "Installed 1.0.0") if part not in text]
    runner.check(not missing, f"Requirements does not show {missing}")
    open_tab(session, "Files")
    session.wait_text("An install writes 1 file")
    runner.check(session.exists(name="beta-kit/main.lua"), "Files does not list the planned file")
    open_tab(session, "History")
    session.wait_text("No operations for this mod yet.")
    _assert_clean_ui(runner, session, "pages-2-tabs")
    open_tab(session, "Requirements (1)")
    session.click(name="Alpha Kit", control_type="HyperlinkControl")
    session.wait_control(name="Uninstall Alpha Kit", control_type="ButtonControl")


def journey_pages(runner):
    """17. The game pages, a mod page, an install that outlives a page change, the smallest window."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    game = fx.root / "game"
    game.mkdir()
    (game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")
    _publish(
        fx,
        "alpha-kit",
        "Alpha Kit",
        authors=["Ana Fixture"],
        summary="A short summary.",
        homepage=HOMEPAGE,
    )
    _publish(
        fx,
        "beta-kit",
        "Beta Kit",
        dependencies=["alpha-kit"],
        dependency_versions={"alpha-kit": ">=1.0.0"},
    )

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _open_game(session, "Balatro", "Home")
    session.wait_control(name="3 mods to install", control_type="HyperlinkControl")
    runner.check(session.exists(name="0 installed mods"), "Home does not count the installed mods")
    for page in PAGES:
        open_page(session, page)
        runner.check(
            _current_pages(session) == [page],
            f"The current page is {_current_pages(session)}, not {page}",
        )
        runner.check(
            session.exists(name=INSTALLED_ACTIONS[0]) == (page == "Installed"),
            f"Install archive is on the wrong page: {page}",
        )

    open_page(session, "Browse")
    session.activate(session.wait_control(name="Install Alpha Kit", control_type="ButtonControl"))
    open_page(session, "Collections")
    _wait_toast(session, "Install done", "the install that started on Browse")
    runner.check(
        [package.get("mod_id") for package in _packages(fx, game)] == ["alpha-kit"],
        "The install that started on Browse is not in the CLI list",
    )
    open_page(session, "Home")
    session.wait_control(name="1 installed mod", control_type="HyperlinkControl")

    open_page(session, "Installed")
    session.wait_control(name="Uninstall Alpha Kit", control_type="ButtonControl")
    runner.check(not session.exists(name="Install Beta Kit"), "Installed lists a mod to install")
    session.click(name="Open details for Alpha Kit", control_type="HyperlinkControl")
    _check_mod_page(runner, session, fx)
    session.activate(
        session.wait_control(name=f"Back to the {GAME_ID} library", control_type="HyperlinkControl")
    )
    session.wait_for(lambda s: _current_pages(s) == ["Installed"], "the page before the details")
    _assert_clean_ui(runner, session, "pages-1-installed")

    open_page(session, "Browse")
    session.activate(
        session.wait_control(name="Open details for Beta Kit", control_type="HyperlinkControl")
    )
    _check_tabs(runner, session)
    session.click(name=f"Back to the {GAME_ID} library", control_type="HyperlinkControl")

    _check_smallest(runner, session)
    open_page(session, "Browse")
    session.activate(
        session.wait_control(name="Open details for Alpha Kit", control_type="HyperlinkControl")
    )
    session.wait_control(name="Uninstall Alpha Kit", control_type="ButtonControl")
    problems = [
        found
        for name in ("Uninstall Alpha Kit", "Keep Alpha Kit at this version", "More actions")
        if (found := _outside(session, name, "ButtonControl"))
    ]
    runner.check(not problems, f"The mod page does not fit the smallest window: {problems}")
    app.close()
