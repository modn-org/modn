"""Settings screen journey (#415 + update channel preferences) for the desktop verifier."""

import json
import os
import time

from fixtures import Fixture
from lifecycle import _app, _assert_clean_ui, _cli_path
import uia


def journey_settings(runner):
    """25. First start offers to fetch main; Settings shows buckets, Nexus, cache prune, and updates."""
    fx = Fixture("settings")
    runner.cleanup.append(fx.remove)

    unused = fx.root / "cache" / "balatro#unused-mod#1.0.0#aaaaaaa.zip"
    unused.parent.mkdir(parents=True, exist_ok=True)
    unused.write_bytes(b"unused-fixture-archive-bytes" * 64)
    two_hours_ago = time.time() - 7200
    os.utime(unused, (two_hours_ago, two_hours_ago))

    app = _app(fx, _cli_path()).launch()
    runner.cleanup.append(app.kill)
    session = app.session

    session.wait_control(name="Download the official main catalog", control_type="ButtonControl")
    runner.check(
        "Download the official mod catalog" in session.text(),
        "First start did not offer to download the missing main catalog",
    )
    _assert_clean_ui(runner, session, "settings-1-missing-main")

    session.click(name="Settings", control_type="HyperlinkControl")
    prune_name = "Remove unused cached archives after confirmation"
    session.wait_for(
        lambda s: [
            c for c in s.find_all(name=prune_name, control_type="ButtonControl") if c.IsEnabled
        ],
        "enabled Remove unused cached archives button",
    )
    text = session.text()
    for heading in ("Buckets", "Accounts", "Storage", "Appearance", "Updates"):
        runner.check(heading in text, f"Settings screen missing {heading} section")
    runner.check(
        "undo may need a new download" in text.lower(),
        "Storage section does not warn that undo may need a new download",
    )
    _assert_clean_ui(runner, session, "settings-2-loaded")

    session.click(name=prune_name, control_type="ButtonControl")
    dialog = uia.dialog_for(session)
    runner.check(
        "undo may need a new download" in uia.dialog_text(dialog).lower(),
        "Cache prune dialog does not warn that undo may need a new download",
    )
    uia.answer_dialog(dialog, session, "Yes")
    session.wait_for(lambda _: not unused.exists(), "unused cached archive to be removed")
    _assert_clean_ui(runner, session, "settings-3-pruned")

    nightly = session.wait_control(name="Nightly", control_type="RadioButtonControl")
    session.activate(nightly)
    updates_file = fx.state / "updates.json"
    session.wait_for(
        lambda _: updates_file.is_file()
        and json.loads(updates_file.read_text(encoding="utf-8")).get("channel") == "nightly",
        "nightly update channel to persist in updates.json",
    )
    _assert_clean_ui(runner, session, "settings-4-updates")
    app.close()
