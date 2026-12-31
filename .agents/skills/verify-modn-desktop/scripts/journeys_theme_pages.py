"""The theme checks on each game page, the collection page and the mod page."""

import uia
from harness import open_page
from journeys_pages import INSTALLED_ACTIONS
from lifecycle import GAME_ID, _assert_clean_ui, open_tab
from theme_fixture import COLLECTION_NAME, taller

LINK = "HyperlinkControl"
BUTTON = "ButtonControl"
MOD_LINK = "Open details for Fixture Pack"
PAGE_CONTROLS = {
    "Home": ("0 installed mods", LINK),
    "Browse": (MOD_LINK, LINK),
    "Installed": (INSTALLED_ACTIONS[0], BUTTON),
    "Collections": (COLLECTION_NAME, LINK),
}
COLLECTION_PAGE = "collection page"
MOD_PAGE = "mod page"
INSTALL_REVIEW = "Review the install plan"
NO_OPERATIONS = "No operations for this mod yet."


def _box_height(session, name, control_type):
    return session.wait_control(name=name, control_type=control_type).BoundingRectangle.height()


def _follow(session, name):
    link = session.wait_control(name=name, control_type=LINK)
    count = len(session.find_all(name=name, control_type=LINK))
    uia.require(count == 1, f"The page has {count} links with the name {name!r}")
    session.activate(link)


def page_heights(runner, step, session):
    """Opens each page and returns the height of one control in its own content."""
    heights = {}
    for page, control in PAGE_CONTROLS.items():
        open_page(session, page)
        heights[page] = _box_height(session, *control)
    _follow(session, COLLECTION_NAME)
    heights[COLLECTION_PAGE] = _box_height(
        session, "Install all mods of this collection", BUTTON
    )
    _follow(session, "← Collections")
    open_page(session, "Browse")
    _follow(session, MOD_LINK)
    heights[MOD_PAGE] = _box_height(session, "Description", "TabItemControl")
    _check_hidden_panels(runner, step, session)
    _follow(session, f"Back to the {GAME_ID} library")
    session.wait_control(name=MOD_LINK, control_type=LINK)
    return heights


def _check_hidden_panels(runner, step, session):
    open_tab(session, "History")
    session.wait_text(NO_OPERATIONS)
    runner.check(
        not session.exists(name=INSTALL_REVIEW),
        f"step {step}: the History tab also shows the Files tab",
    )
    open_tab(session, "Files")
    session.wait_control(name=INSTALL_REVIEW, control_type=BUTTON)
    runner.check(
        NO_OPERATIONS not in session.text(),
        f"step {step}: the Files tab also shows the History tab",
    )
    _assert_clean_ui(runner, session, f"themes-{step}-mod-page")


def check_growth(runner, step, before, after):
    small = [
        page
        for page in before
        if before[page] <= 0 or not taller(after[page], before[page])
    ]
    runner.check(
        not small,
        f"step {step}: the theme does not style {small}: {before} before, {after} after",
    )
