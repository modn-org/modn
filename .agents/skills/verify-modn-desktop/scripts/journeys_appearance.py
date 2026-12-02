"""The `appearance` desktop journey for the Modn verifier.

The journey selects Dark and Light in the Theme panel, checks the stored
`appearance.json`, the native title-bar theme and a restart. It finishes on
System and compares the title bar with the Windows app theme.
"""

import ctypes
import json
import time
import winreg

from fixtures import Fixture
from harness import BINARIES, App
from journeys_themes_support import press

APPEARANCE_FILE = "appearance.json"
PERSONALIZE_KEY = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
DARK_MODE_VALUE = "AppsUseLightTheme"
DWMWA_USE_IMMERSIVE_DARK_MODE = 20
DWMWA_USE_IMMERSIVE_DARK_MODE_OLD = 19


def _system_dark():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, PERSONALIZE_KEY) as key:
            value, _ = winreg.QueryValueEx(key, DARK_MODE_VALUE)
    except OSError:
        return False
    return value == 0


def _dark_frame(session):
    handle = session.window.NativeWindowHandle
    for attribute in (DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_USE_IMMERSIVE_DARK_MODE_OLD):
        value = ctypes.c_int(-1)
        result = ctypes.windll.dwmapi.DwmGetWindowAttribute(
            handle, attribute, ctypes.byref(value), ctypes.sizeof(value)
        )
        if result == 0:
            return bool(value.value)
    return None


def _mode(fx):
    path = fx.state / APPEARANCE_FILE
    try:
        return json.loads(path.read_text(encoding="utf-8")).get("appearance")
    except (OSError, json.JSONDecodeError):
        return None


def _wait(runner, step, description, predicate, timeout=45):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        last = predicate()
        if last:
            return last
        time.sleep(0.1)
    runner.check(False, f"step {step}: timed out waiting for {description}; last was {last}")
    return last


def _open_panel(runner, step, session):
    press(session.wait_control(name="Theme", control_type="ButtonControl"))
    _wait(
        runner,
        step,
        "the appearance choices",
        lambda: session.find_all(name="Dark", control_type="ButtonControl"),
    )


def _choose(runner, step, session, name):
    controls = session.find_all(name=name, control_type="ButtonControl")
    runner.check(
        len(controls) == 1,
        f"step {step}: expected one {name} choice, found {len(controls)}",
    )
    press(controls[0])


def _wait_mode(runner, step, fx, mode):
    return _wait(
        runner,
        step,
        f"the stored {mode} appearance",
        lambda: _mode(fx) == mode,
    )


def _wait_frame(runner, step, session, dark):
    return _wait(
        runner,
        step,
        f"a {'dark' if dark else 'light'} title bar",
        lambda: True if _dark_frame(session) is dark else None,
    )


def journey_appearance(runner):
    """15. System, Dark and Light reach the title bar, the file and a restart."""
    fx = Fixture("appearance")
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    app = App(fx, BINARIES.cli).launch()
    runner.cleanup.append(app.kill)
    session = app.session

    _open_panel(runner, 1, session)
    runner.check(_mode(fx) is None, "step 1: a fresh profile already stores an appearance")
    os_dark = _system_dark()
    runner.check(
        _dark_frame(session) is os_dark,
        f"step 1: the default title bar does not follow the OS (OS dark: {os_dark})",
    )

    _choose(runner, 2, session, "Dark")
    _wait_mode(runner, 2, fx, "dark")
    _wait_frame(runner, 2, session, True)
    runner.check(app.close() in (0, None), "step 2: the app did not exit cleanly")

    app.launch()
    session = app.session
    runner.check(
        _dark_frame(session) is True,
        "step 3: a restart lost the dark title bar",
    )
    _open_panel(runner, 3, session)
    _choose(runner, 4, session, "Light")
    _wait_mode(runner, 4, fx, "light")
    _wait_frame(runner, 4, session, False)

    _choose(runner, 5, session, "System")
    _wait_mode(runner, 5, fx, "system")
    os_dark = _system_dark()
    _wait_frame(runner, 5, session, os_dark)

    (fx.evidence / "journey-appearance.json").write_text(
        json.dumps(
            {
                "stored": _mode(fx),
                "system_dark": os_dark,
                "title_bar_dark": _dark_frame(session),
            },
            indent=2,
        ),
        encoding="utf-8",
    )
    runner.check(app.close() in (0, None), "step 5: the app did not exit cleanly")
