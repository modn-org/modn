"""Print the nightly version that follows a workspace version.

A nightly sorts after the release it is built on and before the next one:
``0.11.0`` gives ``0.11.1-nightly.<date>.<run>``.
"""

from __future__ import annotations

import argparse
import re
import sys

RELEASE_PATTERN = re.compile(
    r"^(\d+)\.(\d+)\.(\d+)(-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$"
)


def nightly_version(base: str, date: str, run: str) -> str:
    match = RELEASE_PATTERN.fullmatch(base)
    if not match:
        raise ValueError(f"unexpected workspace version: {base!r}")
    if not re.fullmatch(r"[1-9]\d{7}", date) or not re.fullmatch(r"[1-9]\d*", run):
        raise ValueError(f"unexpected date or run number: {date!r}, {run!r}")
    major, minor, patch, prerelease = match.groups()
    next_patch = int(patch) if prerelease else int(patch) + 1
    return f"{major}.{minor}.{next_patch}-nightly.{date}.{run}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", required=True, help="workspace version")
    parser.add_argument("--date", required=True, help="build date as YYYYMMDD")
    parser.add_argument("--run", required=True, help="workflow run number")
    args = parser.parse_args(argv)
    try:
        print(nightly_version(args.base, args.date, args.run))
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
