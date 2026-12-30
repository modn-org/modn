"""Online site journey: Thunderstore pages come from a local server, and nothing is installed."""

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

from fixtures import Fixture, snapshot, write
from harness import App, open_page
from journeys_images import COLOR, TILE_PIXELS, _png
from journeys_profiles import _click
from lifecycle import GAME_ID, _assert_clean_ui, _cli, _cli_path, _open_game, _packages
from window_pixels import count_color

SITE = "Thunderstore"
LISTING = f"/thunderstore.io/api/cyberstorm/listing/{GAME_ID}/"
ICON = "ccdn.thunderstore.io/live/repository/icons/Team-Boats-1.2.0.png"
MODS = ("Boats", "Rafts")
HEADERS = {"accept", "accept-encoding", "host", "user-agent"}
OFFLINE = "The mod site does not answer. Check your connection and try again."


def _item(name):
    return {
        "namespace": "Team",
        "name": name,
        "description": f"{name} for the sea.",
        "icon_url": f"https://{ICON}",
        "download_count": 4200,
        "rating_count": -1,
        "last_updated": "2026-10-28T15:59:56Z",
        "categories": [{"id": "17", "name": "Vehicles"}],
        "is_deprecated": False,
        "is_nsfw": False,
    }


class _Site:
    """Answers for each provider host, with the host as the first part of the path."""

    def __init__(self):
        self.requests = []
        self.down = False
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
        if url.path == f"{LISTING}Team/Rafts/":
            return self._json({**_item("Rafts"), "latest_version_number": "1.2.0"})
        if url.path == "/thunderstore.io/api/cyberstorm/package/Team/Rafts/versions/":
            created = {"1.1.0": "2025-02-14T18:07:34Z", "1.2.0": "2026-10-28T15:59:55Z"}
            return self._json([
                {"version_number": version, "datetime_created": time}
                for version, time in created.items()
            ])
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


def journey_online(runner):
    """24. The Thunderstore page lists, searches and shows mods, and survives a dead site."""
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
    session.wait_text("4,200 downloads")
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

    headers = set().union(*(names for _, names in site.requests))
    runner.check(headers == HEADERS, f"A request had the headers {headers}")
    runner.check(_packages(fx, fx.game) == [], "Modn installed something")
    runner.check(snapshot(fx.game) == before, "The game folder changed")
    app.close()
