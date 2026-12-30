"""The theme checks on each game page and on the mod page."""

from harness import open_page
from journeys_pages import PAGES
from lifecycle import GAME_ID, _assert_clean_ui, open_tab
from theme_fixture import taller

MOD_LINK = "Open details for Fixture Pack"
MOD_PAGE = "mod page"
INSTALL_REVIEW = "Review the install plan"
NO_OPERATIONS = "No operations for this mod yet."


def _box_height(session, name, control_type):
    return session.wait_control(name=name, control_type=control_type).BoundingRectangle.height()


def page_heights(runner, step, session):
    """Opens each page and returns the height of its navigation or its tabs."""
    heights = {}
    for page in PAGES:
        open_page(session, page)
        heights[page] = _box_height(session, page, "HyperlinkControl")
    open_page(session, "Browse")
    session.click(name=MOD_LINK, control_type="HyperlinkControl")
    heights[MOD_PAGE] = _box_height(session, "Description", "TabItemControl")
    _check_hidden_panels(runner, step, session)
    session.click(name=f"Back to the {GAME_ID} library", control_type="HyperlinkControl")
    session.wait_control(name=MOD_LINK, control_type="HyperlinkControl")
    return heights


def _check_hidden_panels(runner, step, session):
    open_tab(session, "History")
    session.wait_text(NO_OPERATIONS)
    runner.check(
        not session.exists(name=INSTALL_REVIEW),
        f"step {step}: the History tab also shows the Files tab",
    )
    open_tab(session, "Files")
    session.wait_control(name=INSTALL_REVIEW, control_type="ButtonControl")
    runner.check(
        NO_OPERATIONS not in session.text(),
        f"step {step}: the Files tab also shows the History tab",
    )
    _assert_clean_ui(runner, session, f"themes-{step}-mod-page")


def check_growth(runner, step, before, after):
    small = [page for page in before if not taller(after[page], before[page])]
    runner.check(
        not small,
        f"step {step}: the theme does not style {small}: {before} before, {after} after",
    )
