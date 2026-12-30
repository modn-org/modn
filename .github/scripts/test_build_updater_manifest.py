"""Tests for build_updater_manifest.py.

Run with `python -m unittest .github/scripts/test_build_updater_manifest.py`.
"""

from __future__ import annotations

from contextlib import redirect_stderr
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import build_updater_manifest  # noqa: E402

SCRIPT = Path(__file__).resolve().parent / "build_updater_manifest.py"


class BuildUpdaterManifestTests(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = Path(holder.name).resolve()
        self.sig_file = self.root / "Modn_0.11.0_x64-setup.exe.sig"
        self.sig_file.write_text("  dummy-signature  \n", encoding="utf-8")
        self.out = self.root / "dist" / "latest.json"
        self.out.parent.mkdir(parents=True, exist_ok=True)

    def run_cli(
        self,
        *,
        version="0.11.0-nightly.20261230.7",
        notes="Nightly build",
        url="https://github.com/modn-org/modn/releases/download/nightly/Modn.exe",
        sig_file=None,
        out=None,
        pub_date=None,
    ):
        argv = [
            "--version",
            version,
            "--notes",
            notes,
            "--url",
            url,
            "--sig-file",
            str(self.sig_file if sig_file is None else sig_file),
            "--out",
            str(self.out if out is None else out),
        ]
        if pub_date is not None:
            argv.extend(["--pub-date", pub_date])
        stderr = io.StringIO()
        with redirect_stderr(stderr):
            code = build_updater_manifest.main(argv)
        return code, stderr.getvalue()

    def test_generates_valid_manifest(self):
        code, stderr = self.run_cli(pub_date="2026-12-30T05:00:00Z")
        self.assertEqual(code, 0, stderr)
        manifest = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(
            manifest,
            {
                "version": "0.11.0-nightly.20261230.7",
                "notes": "Nightly build",
                "pub_date": "2026-12-30T05:00:00Z",
                "platforms": {
                    "windows-x86_64": {
                        "signature": "dummy-signature",
                        "url": "https://github.com/modn-org/modn/releases/download/nightly/Modn.exe",
                    }
                },
            },
        )

    def test_defaults_pub_date_to_utc_rfc3339(self):
        code, stderr = self.run_cli()
        self.assertEqual(code, 0, stderr)
        manifest = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertRegex(
            manifest["pub_date"],
            r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$",
        )

    def test_missing_sig_file_is_refused_without_output(self):
        code, stderr = self.run_cli(sig_file=self.root / "missing.sig")
        self.assertNotEqual(code, 0)
        self.assertIn("cannot read signature file", stderr)
        self.assertFalse(self.out.exists())

    def test_empty_sig_file_is_refused_without_output(self):
        self.sig_file.write_text(" \n\t\n", encoding="utf-8")
        code, stderr = self.run_cli()
        self.assertNotEqual(code, 0)
        self.assertIn("is empty", stderr)
        self.assertFalse(self.out.exists())

    def test_invalid_utf8_sig_file_is_refused_without_output(self):
        self.sig_file.write_bytes(b"\xff\xfe\x00")
        code, stderr = self.run_cli()
        self.assertNotEqual(code, 0)
        self.assertIn("not valid UTF-8", stderr)
        self.assertFalse(self.out.exists())

    def test_non_https_urls_are_refused_without_output(self):
        for url in [
            "",
            "http://github.com/modn-org/modn/releases/download/v1/Modn.exe",
            "https://",
            "ftp://example.com/Modn.exe",
            "github.com/modn-org/modn/Modn.exe",
            "https://example.com/Modn.exe ",
        ]:
            with self.subTest(url=url):
                code, _ = self.run_cli(url=url)
                self.assertNotEqual(code, 0)
                self.assertFalse(self.out.exists())

    def test_empty_and_invalid_versions_are_refused_without_output(self):
        for version in ["", "   ", "v0.11.0", "0.11", "not-a-version", " 0.11.0"]:
            with self.subTest(version=version):
                code, _ = self.run_cli(version=version)
                self.assertNotEqual(code, 0)
                self.assertFalse(self.out.exists())

    def test_invalid_pub_date_is_refused_without_output(self):
        for pub_date in ["", "2026-12-30", "2026-12-30T05:00:00", "yesterday"]:
            with self.subTest(pub_date=pub_date):
                code, _ = self.run_cli(pub_date=pub_date)
                self.assertNotEqual(code, 0)
                self.assertFalse(self.out.exists())

    def test_failed_run_leaves_existing_output_unchanged(self):
        original = '{"existing": true}\n'
        self.out.write_text(original, encoding="utf-8")
        code, _ = self.run_cli(version="")
        self.assertNotEqual(code, 0)
        self.assertEqual(self.out.read_text(encoding="utf-8"), original)

    def test_cli_process_exits_nonzero_without_output(self):
        result = subprocess.run(
            [
                sys.executable,
                str(SCRIPT),
                "--version",
                "",
                "--notes",
                "bad",
                "--url",
                "http://example.com/Modn.exe",
                "--sig-file",
                str(self.sig_file),
                "--out",
                str(self.out),
            ],
            capture_output=True,
            text=True,
            encoding="utf-8",
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("error:", result.stderr)
        self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
