"""Drive the real Modn Desktop window on Linux through WebKitWebDriver.

One run installs a catalog mod, undoes it, starts the game, checks the content
security policy, manages a Proton game from the app and the CLI, and changes
the handler of `nxm://` links. It uses only a fresh fixture folder: `HOME` and
the XDG folders point into it.

    xvfb-run -a python3 linux_window.py --app A --cli C
"""

import argparse
import base64
import json
import os
import shutil
import signal
import site
import socket
import subprocess
import sys
import tempfile
import time
import traceback
import urllib.error
import urllib.request
from pathlib import Path

import linux_proton
from catalog_fixture import add_catalog_release
from fixtures import Fixture, require, run, snapshot, wait_until, write

GAME = "tools-game"
MOD = "linux-kit"
MOD_NAME = "Linux Kit"
ELEMENT = "element-6066-11e4-a52e-4f735466cecf"
TIMEOUT = 60
PRIVATE_BUS = "MODN_VERIFY_PRIVATE_BUS"
HANDLER = "org.modn.desktop.nxm.desktop"
POLICY = """
const done = arguments[arguments.length - 1];
const blocked = [];
document.addEventListener('securitypolicyviolation', (event) =>
  blocked.push(`${event.effectiveDirective.replace('-elem', '')} ${event.blockedURI}`));
const load = (url) => new Promise((resolve) => {
  const image = new Image();
  image.onload = image.onerror = resolve;
  image.src = url;
});
const urls = ['modn-media://localhost/none', 'modn-theme://localhost/none', 'https://fixture.invalid/a.png'];
const script = document.createElement('script');
script.textContent = 'window.modnInlineRan = true';
document.body.append(script);
Promise.all([...urls.map(load), fetch('https://fixture.invalid/b').catch(() => {})]).then(() =>
  setTimeout(() => done([blocked.sort(), window.modnInlineRan === true]), 200));
"""
BLOCKED = [
    "connect-src https://fixture.invalid/b",
    "img-src https://fixture.invalid/a.png",
    "script-src inline",
]


class DriverError(Exception):
    pass


def free_port():
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


class Window:
    """One app window that WebKitWebDriver starts and controls."""

    def __init__(self, app, arguments, env, evidence):
        self.evidence = evidence
        self.port = free_port()
        self.session = None
        self.log = open(evidence / "webdriver.txt", "w", encoding="utf-8")
        env = {**env, "TAURI_WEBVIEW_AUTOMATION": "true"}
        self.driver = subprocess.Popen(
            ["WebKitWebDriver", f"--port={self.port}"],
            env=env,
            stdout=self.log,
            stderr=self.log,
            start_new_session=True,
        )
        try:
            self._wait_driver()
            options = {"binary": str(app), "args": [str(item) for item in arguments]}
            answer = self._call(
                "POST",
                "/session",
                {"capabilities": {"alwaysMatch": {"webkitgtk:browserOptions": options}}},
            )
            self.session = answer["sessionId"]
            self.request("POST", "/timeouts", {"script": 20_000})
        except BaseException:
            self.close()
            raise

    def _wait_driver(self):
        deadline = time.monotonic() + TIMEOUT
        while True:
            try:
                self._call("GET", "/status")
                return
            except urllib.error.URLError:
                require(self.driver.poll() is None, "WebKitWebDriver stopped")
                require(time.monotonic() < deadline, "WebKitWebDriver does not answer")
                time.sleep(0.1)

    def _call(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        request = urllib.request.Request(
            f"http://127.0.0.1:{self.port}{path}",
            data=data,
            method=method,
            headers={"Content-Type": "application/json"},
        )
        try:
            with urllib.request.urlopen(request, timeout=TIMEOUT) as response:
                return json.load(response)["value"]
        except urllib.error.HTTPError as error:
            value = json.load(error)["value"]
            raise DriverError(f"{value['error']}: {value['message']}") from error

    def request(self, method, path, body=None):
        return self._call(method, f"/session/{self.session}{path}", body)

    def text(self):
        return self.request(
            "POST", "/execute/sync", {"script": "return document.body.innerText;", "args": []}
        )

    def activate(self, selector):
        """Waits for the one visible, enabled match of a CSS selector and presses it."""
        deadline = time.monotonic() + TIMEOUT
        last = "no match"
        while time.monotonic() < deadline:
            try:
                found = self.request(
                    "POST", "/elements", {"using": "css selector", "value": selector}
                )
                if len(found) == 1:
                    element = found[0][ELEMENT]
                    if self.request("GET", f"/element/{element}/enabled"):
                        self.request("POST", f"/element/{element}/click", {})
                        return
                    last = "disabled"
                else:
                    last = f"{len(found)} matches"
            except DriverError as error:
                last = str(error)
            time.sleep(0.1)
        raise AssertionError(f"Cannot press {selector}: {last}; window text: {self.text()[-1500:]}")

    def wait_text(self, wanted):
        deadline = time.monotonic() + TIMEOUT
        while time.monotonic() < deadline:
            if wanted in self.text():
                return
            time.sleep(0.1)
        raise AssertionError(f"The window does not show {wanted!r}: {self.text()[-1500:]}")

    def picture(self, name):
        data = base64.b64decode(self.request("GET", "/screenshot"))
        (self.evidence / f"{name}.png").write_bytes(data)

    def close(self):
        try:
            if self.session is not None:
                self.request("DELETE", "")
        except (DriverError, OSError) as error:
            print(f"The session did not close cleanly: {error}", file=sys.stderr)
        finally:
            self.driver.terminate()
            try:
                self.driver.wait(timeout=20)
            except subprocess.TimeoutExpired:
                print("WebKitWebDriver did not stop by itself", file=sys.stderr)
            try:
                os.killpg(self.driver.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            self.driver.wait()
            self.log.close()


def environment(fixture):
    env = fixture.environment()
    env.update(home_environment(fixture.root / "home"))
    return env


def home_environment(home):
    home.mkdir()
    env = {"HOME": str(home)}
    for name, folder in (
        ("XDG_CONFIG_HOME", ".config"),
        ("XDG_DATA_HOME", ".local/share"),
        ("XDG_STATE_HOME", ".local/state"),
        ("XDG_CACHE_HOME", ".cache"),
    ):
        env[name] = str(home / folder)
    return env


def make_game(fixture):
    game = fixture.root / "game"
    program = game / "Game.exe"
    write(program, f'#!/bin/sh\ntouch "{fixture.root}/played"\n')
    program.chmod(0o755)
    return game


def check_lifecycle(window, fixture, game, results):
    before = snapshot(game)
    window.activate(f'[data-testid="game-card-{GAME}"]')
    window.activate('[data-testid="page-browse"]')
    window.wait_text(MOD_NAME)
    window.picture("browse")

    window.activate(f'[data-testid="mod-tile-{MOD}"] button[aria-label="Install {MOD_NAME}"]')
    window.wait_text("Install done")
    installed = game / "kit" / "init.lua"
    require(installed.read_text(encoding="utf-8") == "return 1", "The install wrote other bytes")
    window.picture("installed")
    results.append("install")

    window.activate('[data-testid="toast-undo"]')
    window.wait_text("Undo done")
    require(snapshot(game) == before, "The undo left a change in the game folder")
    require(not (game / "kit").exists(), "The undo left an empty folder")
    results.append("undo")

    window.activate('[data-testid="library-play"]')
    wait_until((fixture.root / "played").is_file, lambda: "The game did not start")
    results.append("play")


def check_policy(window, results):
    blocked, inline_ran = window.request("POST", "/execute/async", {"script": POLICY, "args": []})
    require(blocked == BLOCKED, f"The content security policy blocked {blocked}")
    require(not inline_ran, "The window ran an inline script")
    results.append("content-security-policy")


def check_link_handler(app, arguments, env, results):
    def handler():
        shown = run(["xdg-mime", "query", "default", "x-scheme-handler/nxm"], env=env)
        return shown.stdout.strip()

    defaults = Path(env["XDG_CONFIG_HOME"]) / "mimeapps.list"
    first = "[Default Applications]\nx-scheme-handler/nxm=other.desktop\ntext/html=web.desktop\n"
    write(defaults, first)
    entries = Path(env["XDG_DATA_HOME"]) / "applications"
    write(entries / "other.desktop", "[Desktop Entry]\nType=Application\nName=Other\nExec=/usr/bin/true %u\n")
    require(handler() == "other.desktop", f"The first handler is {handler()!r}")

    changed = run([app, *arguments, "--register-nxm-handler", "--silent"], env=env)
    require(changed.returncode == 0, f"The registration failed: {changed.stderr}")
    require(handler() == HANDLER, f"The handler is {handler()!r}")
    entry = (entries / HANDLER).read_text(encoding="utf-8")
    require(f"Exec={app} " in entry or f'Exec="{app}" ' in entry, f"The desktop entry starts another program: {entry}")
    checked = run(["desktop-file-validate", entries / HANDLER], env=env)
    require(checked.returncode == 0, f"The desktop entry is not valid: {checked.stdout}")

    changed = run([app, *arguments, "--unregister-nxm-handler", "--silent"], env=env)
    require(changed.returncode == 0, f"The removal failed: {changed.stderr}")
    require(handler() == "other.desktop", f"The restored handler is {handler()!r}")
    require(defaults.read_text(encoding="utf-8") == first, "The list of defaults changed")
    require(not (entries / HANDLER).exists(), "The desktop entry of Modn is still there")
    results.append("nxm-handler")


def verify(app, cli, fixture):
    results = []
    env = environment(fixture)
    game = make_game(fixture)
    add_catalog_release(
        fixture, GAME, MOD, "1.0.0", {"kit/init.lua": "return 1"}, name=MOD_NAME
    )
    proton = linux_proton.ProtonGame(fixture, env)
    fixture.register(cli, GAME, game, env=env)
    arguments = ["--state-dir", fixture.state, "--data-dir", fixture.data]
    if cli.parent != app.parent:
        arguments += ["--backend", cli]
    window = Window(app, arguments, env, fixture.evidence)
    try:
        check_lifecycle(window, fixture, game, results)
        check_policy(window, results)
        linux_proton.check_app(window, proton, results)
    except BaseException:
        window.picture("failure")
        raise
    finally:
        window.close()
    linux_proton.check_cli(cli, fixture.state, env, proton, results)
    check_link_handler(app, arguments, env, results)
    return results


def run_on_private_bus():
    """A running Modn on the bus of the user would take over the test app."""
    env = {**os.environ, PRIVATE_BUS: "1", "GDK_BACKEND": "x11"}
    # GTK would open the window on the desktop of the user, not in Xvfb.
    env.pop("WAYLAND_DISPLAY", None)
    env.pop("MODN_NEXUS_API_KEY", None)
    with tempfile.TemporaryDirectory(
        prefix="modn-desktop-bus-", ignore_cleanup_errors=True
    ) as folder:
        # The bus starts services, and they must not use the files of the user.
        env.update(home_environment(Path(folder) / "home"))
        env["PYTHONUSERBASE"] = site.getuserbase()
        runtime = Path(folder) / "runtime"
        runtime.mkdir(mode=0o700)
        env["XDG_RUNTIME_DIR"] = str(runtime)
        command = ["dbus-run-session", "--", sys.executable, *sys.argv]
        return subprocess.run(command, env=env, check=False).returncode


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", type=Path, required=True)
    parser.add_argument("--cli", type=Path, required=True)
    options = parser.parse_args()
    for tool in ("WebKitWebDriver", "dbus-run-session", "xdg-mime", "desktop-file-validate"):
        require(shutil.which(tool), f"{tool} is not on PATH")
    if PRIVATE_BUS not in os.environ:
        return run_on_private_bus()

    fixture = Fixture()
    try:
        results = verify(options.app.resolve(), options.cli.resolve(), fixture)
    except Exception:
        traceback.print_exc()
        print(f"FAIL evidence: {fixture.evidence}")
        return 1
    finally:
        fixture.remove()
    print(f"PASS {len(results)} checks: {', '.join(results)}; evidence: {fixture.evidence}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
