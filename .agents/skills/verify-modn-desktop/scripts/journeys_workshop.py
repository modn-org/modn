"""Collections, pins, Update all and Recover journey for the desktop verifier.

The journey proves the Milestone 12 Library operations on one disposable
installation: the first-install `main` suggestion, a one-click community
collection that Modn never suggests, a pin that Update all skips, and Recover
after an interrupted transaction.
"""

import json
import sqlite3
from contextlib import closing

import uia
from catalog_fixture import add_catalog_release
from fixtures import Fixture, write
from harness import open_page
from lifecycle import (
    GAME_ID,
    _app,
    _assert_clean_ui,
    _back_home,
    _cli,
    _cli_path,
    _open_game,
    _packages,
    _wait_toast,
    wait_for_install_toast_to_expire,
)

MAIN_MODS = {"alpha-kit": "Alpha Kit", "beta-kit": "Beta Kit"}
COMMUNITY_MOD = ("gamma-kit", "Gamma Kit")


def _files(mod_id, version):
    return {f"Mods/{mod_id}/main.lua": f"-- {mod_id} {version}\n"}


def _collection(bucket, collection_id, name, mods, suggest):
    record = {
        "schema_version": 1,
        "id": collection_id,
        "game": GAME_ID,
        "name": name,
        "summary": f"{name} for the verifier.",
        "mods": list(mods),
        "suggest_on_first_install": suggest,
    }
    write(bucket / "collections" / GAME_ID / f"{collection_id}.json", json.dumps(record))


def _community_bucket(fx):
    bucket = fx.root / "community"
    write(
        bucket / "bucket.json",
        json.dumps({"schema_version": 2, "name": "community", "title": "Community"}),
    )
    return bucket


def _publish(fx, version, community):
    for mod_id, name in MAIN_MODS.items():
        add_catalog_release(fx, GAME_ID, mod_id, version, _files(mod_id, version), name=name)
    mod_id, name = COMMUNITY_MOD
    add_catalog_release(
        fx, GAME_ID, mod_id, version, _files(mod_id, version), name=name, bucket=community
    )


def _versions(fx, game):
    return {
        package.get("mod_id"): (package.get("version"), package.get("pinned") is True)
        for package in _packages(fx, game)
    }


def _pending_count(fx):
    with closing(sqlite3.connect(fx.state / "state.sqlite")) as connection:
        return connection.execute("SELECT COUNT(*) FROM pending_transactions").fetchone()[0]


def _interrupt(fx):
    """Leaves one pending transaction, as a killed backend would."""
    with closing(sqlite3.connect(fx.state / "state.sqlite")) as connection, connection:
        game_path = connection.execute(
            "SELECT game_path FROM managed_packages LIMIT 1"
        ).fetchone()[0]
        connection.execute(
            "INSERT INTO pending_transactions"
            " (id, action, status, game_path, package_id, archive_blake3)"
            " VALUES ('verifier-pending', 'install', 'pending', ?1, 'verifier', NULL)",
            [game_path],
        )


def _reopen(session, page="Browse"):
    _back_home(session)
    _open_game(session, "Balatro", page)


def _click_enabled(session, name, timeout=90):
    session.wait_for(
        lambda s: [c for c in s.find_all(name=name) if c.IsEnabled],
        f"enabled {name}",
        timeout=timeout,
    )
    session.click(name=name)


def _pin_button(session, mod_id):
    return session.exists(name=f"Keep {MAIN_MODS[mod_id]} at this version")


def _select_filter(session, name):
    session.activate(session.wait_control(name=name, control_type="TabItemControl"))


def _check_toolbar(runner, session):
    session.wait_for(lambda s: _pin_button(s, "alpha-kit"), "the installed tiles")
    _select_filter(session, "Available")
    session.wait_for(
        lambda s: not _pin_button(s, "alpha-kit") and not _pin_button(s, "beta-kit"),
        "the Available filter without installed mods",
    )
    _select_filter(session, "Installed")
    session.wait_for(
        lambda s: _pin_button(s, "alpha-kit") and _pin_button(s, "beta-kit"),
        "the Installed filter with both mods",
    )
    search = session.wait_control(name="Search mods", control_type="EditControl")
    session.set_text(search, "beta")
    session.wait_for(
        lambda s: _pin_button(s, "beta-kit") and not _pin_button(s, "alpha-kit"),
        "the search result for beta",
    )
    _assert_clean_ui(runner, session, "workshop-toolbar")
    session.set_text(search, "")
    _select_filter(session, "All")
    session.wait_for(lambda s: _pin_button(s, "alpha-kit"), "the full grid")
    runner.check(
        session.exists(prefix="Play ", control_type="ButtonControl"),
        "The Library header has no Play button",
    )


def journey_workshop(runner):
    """14. Suggestion, community collection, pin, Update all and Recover."""
    fx = Fixture()
    runner.cleanup.append(fx.remove)
    main = fx.main_bucket()
    community = _community_bucket(fx)
    game = fx.root / "game"
    game.mkdir()
    (game / "Balatro.exe").write_bytes(b"fixture")
    registered = _cli(fx, "game", "add", GAME_ID, "--path", game)
    runner.check(registered.returncode == 0, f"game add failed: {registered.stderr}")
    _publish(fx, "1.0.0", community)
    _collection(main, "essentials", "Essentials", MAIN_MODS, suggest=True)
    _collection(community, "extras", "Extras", [COMMUNITY_MOD[0]], suggest=True)
    added = _cli(fx, "bucket", "add", "community", community)
    runner.check(added.returncode == 0, f"bucket add failed: {added.stderr}")

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session
    _open_game(session, "Balatro")

    session.wait_for(
        lambda s: s.find_all(name="Suggested collection: Essentials"),
        "the Essentials suggestion",
        timeout=60,
    )
    runner.check(
        not session.exists(name="Suggested collection: Extras"),
        "A community collection was suggested",
    )
    _click_enabled(session, "Install the selected mods of Essentials")
    _wait_toast(session, "Install done", "the suggested collection install")
    versions = _versions(fx, game)
    runner.check(
        all(versions.get(mod) == ("1.0.0", False) for mod in MAIN_MODS),
        f"The suggestion did not install both main mods: {versions}",
    )
    runner.check(COMMUNITY_MOD[0] not in versions, "The suggestion installed a community mod")
    _assert_clean_ui(runner, session, "workshop-1-suggestion")
    wait_for_install_toast_to_expire(session, "the community collection")
    _reopen(session)
    runner.check(
        not session.exists(name="Suggested collection: Essentials"),
        "The answered suggestion came back",
    )
    _check_toolbar(runner, session)

    open_page(session, "Collections")
    _click_enabled(session, "Install the collection Extras from community")
    _wait_toast(session, "Install done", "the community collection install")
    versions = _versions(fx, game)
    runner.check(
        versions.get(COMMUNITY_MOD[0]) == ("1.0.0", False),
        f"The community collection did not install {COMMUNITY_MOD[0]}: {versions}",
    )
    _assert_clean_ui(runner, session, "workshop-2-community-collection")
    wait_for_install_toast_to_expire(session, "the pin")

    open_page(session, "Installed")
    alpha = MAIN_MODS["alpha-kit"]
    _click_enabled(session, f"Keep {alpha} at this version")
    _wait_toast(session, f"{alpha} pinned", "the pin")
    runner.check(
        _versions(fx, game).get("alpha-kit") == ("1.0.0", True),
        f"CLI does not list alpha-kit as pinned: {_versions(fx, game)}",
    )

    _publish(fx, "2.0.0", community)
    _reopen(session, "Installed")
    _click_enabled(session, "Update 2 mods")
    _wait_toast(session, "Updated 2 mods", "Update all")
    versions = _versions(fx, game)
    runner.check(
        versions.get("alpha-kit") == ("1.0.0", True),
        f"Update all changed the pinned mod: {versions}",
    )
    runner.check(
        versions.get("beta-kit", (None,))[0] == "2.0.0"
        and versions.get(COMMUNITY_MOD[0], (None,))[0] == "2.0.0",
        f"Update all did not update the unpinned mods: {versions}",
    )
    _assert_clean_ui(runner, session, "workshop-3-update-all")

    _interrupt(fx)
    runner.check(_pending_count(fx) == 1, "The fixture left no pending transaction")
    _click_enabled(session, f"Allow updates of {alpha}")
    _click_enabled(session, "Recover the interrupted operation", timeout=30)
    _wait_toast(session, "Recovered 1 interrupted operations", "Recover")
    runner.check(_pending_count(fx) == 0, "Recover left a pending transaction")
    uia.require(
        _versions(fx, game).get("beta-kit", (None,))[0] == "2.0.0",
        "Recover disturbed the installed mods",
    )
    _assert_clean_ui(runner, session, "workshop-4-recover")
    app.close()
