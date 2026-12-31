"""Online site journey: Thunderstore pages, releases and archives come from a local server."""

import io
import json
import shutil
import threading
import zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

from approval_support import check_ask, wait_ask
from fixtures import SYSTEM32, Fixture, snapshot, write
from harness import App, open_page
from journeys_images import COLOR, TILE_PIXELS, _png
from journeys_profiles import _click
from lifecycle import (
    GAME_ID,
    _assert_clean_ui,
    _cli,
    _cli_path,
    _content,
    _open_game,
    _packages,
    _toast_undo,
    _wait_toast,
    wait_for_install_toast_to_expire,
)
from window_pixels import count_color

SITE = "Thunderstore"
LISTING = f"/thunderstore.io/api/cyberstorm/listing/{GAME_ID}/"
ICON = "ccdn.thunderstore.io/live/repository/icons/Team-Boats-1.2.0.png"
MODS = ("Boats", "Rafts")
HEADERS = {"accept", "accept-encoding", "host", "user-agent"}
PACKAGES = "/thunderstore.io/api/experimental/package/Team/"
DOWNLOADS = "/thunderstore.io/package/download/Team/"
PROGRAM = "Rafts/tools/helper.exe"
OFFLINE = "The mod site does not answer. Check your connection and try again."


def _item(name):
    return {
        "namespace": "Team",
        "name": name,
        "description": f"{name} for the sea.",
        "icon_url": f"https://{ICON}",
        "download_count": 42,
        "rating_count": -1,
        "last_updated": "2026-10-28T15:59:56Z",
        "categories": [{"id": "17", "name": "Vehicles"}],
        "is_deprecated": False,
        "is_nsfw": False,
    }


def _archive(name, version):
    packed = io.BytesIO()
    with zipfile.ZipFile(packed, "w") as archive:
        archive.writestr(f"{name}/manifest.json", json.dumps({"id": name}))
        archive.writestr(f"{name}/main.lua", f"-- {version}")
        if version == "1.3.0":
            archive.write(SYSTEM32 / "hostname.exe", PROGRAM)
    return packed.getvalue()


class _Site:
    """Answers for each provider host, with the host as the first part of the path."""

    def __init__(self):
        self.requests = []
        self.down = False
        self.rafts = [("1.1.0", "2025-02-14T18:07:34Z"), ("1.2.0", "2026-10-28T15:59:55Z")]
        site = self

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self):
                site.requests.append((self.path, {name.lower() for name in self.headers}))
                body = None if site.down else site.answer(urlsplit(self.path))
                self.send_response(503 if site.down else 404 if body is None else 200)
                self.send_header("Content-Length", str(len(body or b"")))
                self.end_headers()
                self.wfile.write(body or b"")

            def log_message(self, *_args):
                return

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.address = f"http://127.0.0.1:{self.server.server_port}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def answer(self, url):
        if url.path == f"/{ICON}":
            return _png(64, 64)
        if url.path == LISTING:
            text = parse_qs(url.query).get("q", [""])[0].lower()
            found = [_item(name) for name in MODS if text in name.lower()]
            return self._json({"count": len(found), "next": None, "results": found})
        for name, versions in (("Rafts", self.rafts), ("Boats", self.rafts[:1])):
            if url.path == f"{LISTING}Team/{name}/":
                return self._json({**_item(name), "latest_version_number": versions[-1][0]})
            if url.path == f"/thunderstore.io/api/cyberstorm/package/Team/{name}/versions/":
                return self._json([
                    {"version_number": version, "datetime_created": time}
                    for version, time in versions
                ])
            for version, _ in versions:
                if url.path == f"{PACKAGES}{name}/{version}/":
                    return self._json({
                        "namespace": "Team",
                        "name": name,
                        "version_number": version,
                        "download_url": f"https:/{DOWNLOADS}{name}/{version}/",
                        "dependencies": ["Team-Boats-1.1.0"] if name == "Rafts" else [],
                        "is_active": True,
                    })
                if url.path == f"{DOWNLOADS}{name}/{version}/":
                    return _archive(name, version)
        if url.path == f"/thunderstore.io/api/cyberstorm/community/{GAME_ID}/filters/":
            return self._json({"package_categories": [{"id": "17", "name": "Vehicles"}]})
        return None

    @staticmethod
    def _json(value):
        return json.dumps(value).encode()

    def searches(self):
        return [path for path, _ in self.requests if path.startswith(f"{LISTING}?")]

    def close(self):
        self.server.shutdown()
        self.server.server_close()


def _name_the_site(fx):
    path = fx.main_bucket_dir / "games" / GAME_ID / "module.json"
    module = json.loads(path.read_text(encoding="utf-8"))
    module["providers"] = {"thunderstore": GAME_ID}
    write(path, json.dumps(module))


def _tile(name):
    return {"name": f"Open details for {name}", "control_type": "HyperlinkControl"}


def _change_from_the_page(runner, fx, session, site):
    def raft():
        path = _content(fx) / "Rafts" / "main.lua"
        return path.read_text(encoding="utf-8") if path.exists() else None

    _click(session, **_tile("Rafts"))
    session.wait_text("Not installed")
    _click(session, name="Install Rafts")
    session.wait_text("2 mods, 4 files", timeout=60)
    session.wait_text("A mod runs with all rights of the game.")
    session.wait_text("Team/Boats 1.1.0")
    _assert_clean_ui(runner, session, "online-4-review")
    runner.check(_packages(fx, fx.game) == [], "The review installed something")
    _click(session, name="Install")
    _wait_toast(session, "Install done", "the install from the site")
    session.wait_text("Version 1.2.0 is installed")
    runner.check(len(_packages(fx, fx.game)) == 2, "The needed mod is missing")
    runner.check(raft() == "-- 1.2.0", f"The installed file holds {raft()!r}")

    wait_for_install_toast_to_expire(session, "the update from the site")
    site.rafts.append(("1.3.0", "2026-11-28T15:59:55Z"))
    shutil.rmtree(fx.root / "cache" / "providers")
    _click(session, name="← Back to the list", control_type="HyperlinkControl")
    _click(session, **_tile("Rafts"))
    _click(session, name="Update Rafts")
    session.wait_text("Update from 1.2.0", timeout=60)
    session.wait_text("1 mod, 3 files")
    runner.check(session.exists(name="Programs"), "The review does not name the program")
    session.wait_text("Approval needed: 1 executable.")
    _assert_clean_ui(runner, session, "online-5-update")
    _click(session, name="Update")
    wait_ask(session, "the ask for the program")
    check_ask(runner, session, False, [PROGRAM], "the ask for the program")
    runner.check(raft() == "-- 1.2.0", "The ask changed the mod")
    _click(session, name="Allow")
    _wait_toast(session, "Update done", "the update from the site")
    session.wait_text("Version 1.3.0 is installed")
    runner.check(raft() == "-- 1.3.0", f"The updated file holds {raft()!r}")
    runner.check((_content(fx) / PROGRAM).is_file(), "The update left the program out")
    _toast_undo(session)
    _wait_toast(session, "Undo done", "the undo of the update")
    session.wait_text("Version 1.2.0 is installed")
    runner.check(raft() == "-- 1.2.0", f"The undone file holds {raft()!r}")
    runner.check(not (_content(fx) / PROGRAM).exists(), "The undo left the program")

    _click(session, name="← Back to the list", control_type="HyperlinkControl")
    open_page(session, "Installed")
    session.wait_text("Online mod · 1.2.0")
    _click(session, name="Open details for Team/Rafts", control_type="HyperlinkControl")
    _click(session, name="Uninstall Rafts")
    session.wait_text("Not installed", timeout=60)
    runner.check(raft() is None, "The uninstall left the mod")
    left = [package["provider"]["package"] for package in _packages(fx, fx.game)]
    runner.check(left == ["Team/Boats"], f"The uninstall left {left}")


def journey_online(runner):
    """24. The Thunderstore pages list, search, install, update and undo, and survive a dead site."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    _name_the_site(fx)
    fx.game.mkdir()
    (fx.game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", fx.game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")
    before = snapshot(fx.game)
    site = _Site()
    runner.cleanup.append(site.close)

    app = App(fx, _cli_path(), {"MODN_TEST_PROVIDER_SERVER": site.address}).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _open_game(session, "Balatro", "Home")
    session.wait_control(name=SITE, control_type="HyperlinkControl")
    runner.check(site.requests == [], f"Modn asked the site too early: {site.requests}")

    open_page(session, SITE)
    session.wait_control(**_tile("Boats"))
    session.wait_control(**_tile("Rafts"))
    session.wait_text(f"These mods come from {SITE}. Modn does not review them")
    session.wait_text("42 downloads")
    session.wait_control(name="Vehicles", control_type="CheckBoxControl")
    session.wait_for(
        lambda s: count_color(s.window.NativeWindowHandle, *COLOR) > TILE_PIXELS,
        "the image in a tile of the site",
    )
    _assert_clean_ui(runner, session, "online-1-list")

    search = session.wait_control(name="Search mods", control_type="EditControl")
    search.GetValuePattern().SetValue("raft")
    _click(session, name="Search")
    session.wait_for(lambda s: not s.exists(**_tile("Boats")), "the search without Boats")
    session.wait_control(**_tile("Rafts"))
    runner.check(
        len(site.searches()) == 2 and "&q=raft" in site.searches()[1],
        f"The searches were {site.searches()}",
    )

    _click(session, **_tile("Rafts"))
    session.wait_text("Rafts for the sea.")
    session.wait_text("1.1.0")
    session.wait_text(f"Modn does not review the mods of {SITE}")
    fx.open_file.unlink(missing_ok=True)
    _click(session, name=f"Open on {SITE}")
    session.wait_for(lambda _: fx.open_file.exists(), "the request to open the site")
    opened = fx.open_file.read_text(encoding="utf-8")
    page = f"https://thunderstore.io/c/{GAME_ID}/p/Team/Rafts/"
    runner.check(opened == page, f"The button opened {opened!r}")
    _assert_clean_ui(runner, session, "online-2-mod")

    _click(session, name="← Back to the list", control_type="HyperlinkControl")
    session.wait_control(**_tile("Rafts"))
    runner.check(not session.exists(**_tile("Boats")), "The way back lost the search")
    runner.check(len(site.searches()) == 2, "A fresh answer was asked again")
    site.down = True
    session.wait_control(name="Deprecated mods", control_type="CheckBoxControl")
    session.find_all(name="Deprecated mods", control_type="CheckBoxControl")[0].GetTogglePattern().Toggle()
    session.wait_text(OFFLINE)
    _assert_clean_ui(runner, session, "online-3-offline")
    site.down = False
    _click(session, name="Try again")
    session.wait_control(**_tile("Rafts"))
    runner.check(OFFLINE not in session.text(), "The error stays after a good answer")

    runner.check(_packages(fx, fx.game) == [], "Modn installed something")
    _change_from_the_page(runner, fx, session, site)

    headers = set().union(*(names for _, names in site.requests))
    runner.check(headers == HEADERS, f"A request had the headers {headers}")
    runner.check(snapshot(fx.game) == before, "The game folder changed")
    app.close()
