"""Automatic mod images journey for the desktop verifier.

One `main` mod pins an image of a single colour, and the fixture cache already
holds the file, so no journey step uses the network. The journey counts the
pixels of that colour in the window.
"""

import json
import os
import struct
import time
import zlib

from catalog_fixture import add_catalog_release, blake3_hex
from fixtures import Fixture, write
from lifecycle import (
    GAME_ID,
    _app,
    _assert_clean_ui,
    _cli,
    _cli_path,
    _open_game,
)
from window_pixels import count_color

COLOR = (255, 0, 255)
TILE_PIXELS = 2000
LONG_AGO = 1_000_000_000
SETTING = "Show mod images automatically"


def _png(width, height):
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    rows = (b"\0" + bytes(COLOR) * width) * height
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(rows))
        + chunk(b"IEND", b"")
    )


def _publish_image(fx):
    """Adds the pinned image to Alpha Kit and returns its cache file."""
    image = _png(64, 48)
    pin = blake3_hex(image)
    release = add_catalog_release(
        fx, GAME_ID, "alpha-kit", "1.0.0", {"Mods/alpha-kit/main.lua": "-- alpha\n"},
        name="Alpha Kit",
    )
    record = json.loads(release.manifest.read_text(encoding="utf-8"))
    record["media"] = [
        {"url": "https://fixture.invalid/alpha.png", "blake3": pin, "size": len(image)}
    ]
    write(release.manifest, json.dumps(record))
    cached = fx.root / "cache" / "media" / pin
    cached.parent.mkdir(parents=True, exist_ok=True)
    cached.write_bytes(image)
    os.utime(cached, (LONG_AGO, LONG_AGO))
    return cached


def _was_used(cached):
    return cached.stat().st_mtime > LONG_AGO + 1


def _colored(session):
    return count_color(session.window.NativeWindowHandle, *COLOR)


def _setting(session):
    return session.wait_control(name=SETTING, control_type="CheckBoxControl")


def _stored(fx):
    path = fx.state / "images.json"
    return json.loads(path.read_text(encoding="utf-8")) if path.is_file() else None


def journey_images(runner):
    """16. A tile shows its pinned image, and the off switch stops the download."""
    fx = Fixture("images")
    runner.cleanup.append(fx.remove)
    fx.main_bucket()
    game = fx.game
    game.mkdir()
    (game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")
    cached = _publish_image(fx)

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session

    runner.check(_stored(fx) is None, "A fresh profile already stores an image choice")
    _open_game(session, "Balatro")
    session.wait_for(lambda s: _colored(s) > TILE_PIXELS, "the image in the Alpha Kit tile")
    runner.check(_was_used(cached), "The CLI did not read the cached image")
    _assert_clean_ui(runner, session, "images-1-on")
    session.click(name="Open details for Alpha Kit", control_type="HyperlinkControl")
    session.wait_control(name="Alpha Kit image", control_type="ImageControl")
    runner.check(not session.exists(name="Show images"), "The mod page asks for a shown image")
    _assert_clean_ui(runner, session, "images-1-mod-page")

    session.click(name=f"Back to the {GAME_ID} library", control_type="HyperlinkControl")
    session.wait_control(name="Back to games", control_type="HyperlinkControl")
    session.click(name="Settings", control_type="HyperlinkControl")
    session.wait_control(name=SETTING, control_type="CheckBoxControl")
    runner.check(
        "sees your IP address" in session.text(), "The setting does not name the IP address"
    )
    _setting(session).GetTogglePattern().Toggle()
    session.wait_for(lambda _: _stored(fx) == {"automatic": False}, "the stored off choice")
    os.utime(cached, (LONG_AGO, LONG_AGO))
    session.click(name="Games", control_type="HyperlinkControl")
    _open_game(session, "Balatro")
    session.wait_control(name="Open details for Alpha Kit", control_type="HyperlinkControl")
    time.sleep(3)
    runner.check(_colored(session) == 0, "A tile shows an image while the setting is off")
    runner.check(not _was_used(cached), "Modn loaded an image while the setting was off")
    _assert_clean_ui(runner, session, "images-2-off")

    session.click(name="Open details for Alpha Kit", control_type="HyperlinkControl")
    session.activate(session.wait_control(name="Show images", control_type="ButtonControl"))
    session.wait_for(lambda s: _colored(s) > 0, "the image after Show images")
    runner.check(_was_used(cached), "Show images did not load the image")
    _assert_clean_ui(runner, session, "images-3-show")
    app.close()
