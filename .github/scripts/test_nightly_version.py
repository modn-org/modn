"""Tests for nightly_version.py.

Run with `python .github/scripts/test_nightly_version.py`.
"""

from __future__ import annotations

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

from nightly_version import nightly_version  # noqa: E402


class NightlyVersionTests(unittest.TestCase):
    def test_a_release_gives_a_nightly_of_the_next_patch(self):
        self.assertEqual(
            nightly_version("0.11.0", "20261230", "7"), "0.11.1-nightly.20261230.7"
        )
        self.assertEqual(
            nightly_version("1.2.9+build.3", "20261230", "10"),
            "1.2.10-nightly.20261230.10",
        )

    def test_a_prerelease_keeps_its_patch(self):
        self.assertEqual(
            nightly_version("0.12.0-beta.1", "20261230", "7"),
            "0.12.0-nightly.20261230.7",
        )

    def test_other_input_is_refused(self):
        for base, date, run in [
            ("0.11", "20261230", "7"),
            ("v0.11.0", "20261230", "7"),
            ("0.11.0", "2026-12-30", "7"),
            ("0.11.0", "20261230", "07"),
            ("0.11.0", "20261230", ""),
        ]:
            with self.subTest(base=base, date=date, run=run):
                with self.assertRaises(ValueError):
                    nightly_version(base, date, run)


if __name__ == "__main__":
    unittest.main()
