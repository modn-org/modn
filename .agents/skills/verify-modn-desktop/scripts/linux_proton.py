"""Check one Steam game that runs through Proton, from the app and the CLI.

The fixture home holds a Steam library, the game and its Proton prefix. The
catalog has one mod for the game folder and one for the content root in the
prefix. A stand-in for `xdg-open` records the address that starts the game.
"""

import json

from catalog_fixture import add_catalog_release
from fixtures import require, run, snapshot, wait_until, write

GAME = "balatro"
APP_ID = "2379780"
ADDRESS = f"steam://rungameid/{APP_ID}"
LOADER, LOADER_NAME = "proton-loader", "Proton Loader"
MOD, MOD_NAME = "proton-mod", "Proton Mod"
OVERRIDES = ("MODN_APPDATA", "MODN_STORE_LIBRARIES")


class ProtonGame:
    def __init__(self, fixture, env):
        steamapps = fixture.root / "home" / ".local" / "share" / "Steam" / "steamapps"
        self.folder = steamapps / "common" / "Balatro"
        self.prefix = steamapps / "compatdata" / APP_ID / "pfx"
        roaming = self.prefix / "drive_c" / "users" / "steamuser" / "AppData" / "Roaming"
        self.loader = self.folder / "winmm.dll"
        self.mod = roaming / "Balatro" / "Mods" / MOD / "main.lua"
        self.starts = fixture.root / "started.txt"

        library = json.dumps(str(steamapps.parent), ensure_ascii=False)
        write(
            steamapps / "libraryfolders.vdf",
            f'"libraryfolders"\n{{\n\t"0"\n\t{{\n\t\t"path"\t\t{library}\n\t}}\n}}\n',
        )
        write(
            steamapps / f"appmanifest_{APP_ID}.acf",
            f'"AppState"\n{{\n\t"appid"\t\t"{APP_ID}"\n\t"name"\t\t"Fixture"\n'
            '\t"installdir"\t\t"Balatro"\n}\n',
        )
        write(self.folder / "Balatro.exe", "fixture")
        write(roaming / "Balatro" / "settings.jkr", "the settings of the player")
        self.mod.parent.parent.mkdir()
        self.before = self.contents()

        opener = fixture.root / "bin" / "xdg-open"
        write(opener, f'#!/bin/sh\nprintf "%s\\n" "$1" >> "{self.starts}"\n')
        opener.chmod(0o755)
        env["PATH"] = f"{opener.parent}:{env['PATH']}"
        for name in OVERRIDES:
            env.pop(name, None)

        add_catalog_release(
            fixture, GAME, LOADER, "1.0.0", {"winmm.dll": b"MZ"}, native_injector=True, name=LOADER_NAME
        )
        add_catalog_release(fixture, GAME, MOD, "1.0.0", {f"{MOD}/main.lua": "return 1"}, name=MOD_NAME)

    def contents(self):
        folders = {path for root in (self.folder, self.prefix) for path in root.rglob("*") if path.is_dir()}
        return folders, snapshot(self.folder), snapshot(self.prefix)

    def started(self):
        return self.starts.read_text(encoding="utf-8") if self.starts.exists() else ""

    def wait_start(self, count):
        wait_until(
            lambda: self.started() == f"{ADDRESS}\n" * count,
            lambda: f"Steam did not get start {count}: {self.started()!r}",
        )

    def require_mods(self):
        require(self.loader.read_bytes() == b"MZ", "The game folder has another loader")
        require(self.mod.read_text(encoding="utf-8") == "return 1", "The prefix has another mod")


def wait_installed(window, mod_id):
    tile = f'[data-testid="mod-tile-{mod_id}"][data-installed="true"]'
    wait_until(
        lambda: window.request("POST", "/elements", {"using": "css selector", "value": tile}),
        lambda: f"The app did not install {mod_id}: {window.text()[-1500:]}",
    )


def check_app(window, game, results):
    card = f'[data-testid="game-card-{GAME}"]'
    window.activate('[data-testid="nav-home"]')
    window.activate(f'{card}[data-state="detected"]')
    window.activate(f'{card}[data-state="registered"]')
    window.activate('[data-testid="page-browse"]')

    window.activate(f'[data-testid="mod-tile-{LOADER}"] button[aria-label="Install {LOADER_NAME}"]')
    window.activate('[data-testid="ask-allow"]')
    wait_installed(window, LOADER)
    window.activate(f'[data-testid="mod-tile-{MOD}"] button[aria-label="Install {MOD_NAME}"]')
    wait_installed(window, MOD)
    game.require_mods()
    window.picture("proton-installed")

    window.activate('[data-testid="library-play"]')
    game.wait_start(1)

    window.activate('[data-testid="library-recent"]')
    for mod_id in (MOD, LOADER):
        window.activate(f'[data-testid="recent-undo"][aria-label="Undo Installed {mod_id}"]')
        window.wait_text(f"Uninstalled {mod_id}")
    require(game.contents() == game.before, "The undo in the app left a change")
    results.append("proton-app")


def check_cli(cli, state, env, game, results):
    def modn(*arguments):
        done = run([cli, "--json", "--state-dir", state, *arguments], env=env)
        require(done.returncode == 0, f"modn {arguments} failed: {done.stdout} {done.stderr}")
        return done

    modn("game", "remove", GAME, "--path", game.folder)
    found = json.loads(modn("game", "detect", "--register").stdout)["installations"]
    paths = [item["path"] for item in found if item["game_id"] == GAME]
    require(paths == [str(game.folder)], f"The CLI found {found}")

    def install(mod_id, *approvals):
        done = modn("--game", GAME, "install", mod_id, "--yes", "--path", game.folder, *approvals)
        return json.loads(done.stdout)["operation_id"]

    operations = [install(LOADER, "--allow-native-injector"), install(MOD)]
    game.require_mods()

    played = modn("play", GAME)
    require("LAUNCH_WINE_DLL_OVERRIDE" in played.stdout + played.stderr, "No DLL override warning")
    game.wait_start(2)

    for operation in reversed(operations):
        modn("undo", operation, "--yes")
    require(game.contents() == game.before, "The undo of the CLI left a change")
    results.append("proton-cli")
