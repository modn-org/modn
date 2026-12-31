"""Build a Tauri v2 updater ``latest.json`` manifest.

Validates the version, installer URL, timestamp and signature before writing the
manifest. The signature must name the given version and come from the key whose
public half is ``--public-key``. Invalid input exits non-zero without writing
``--out``.
"""

from __future__ import annotations

import argparse
import base64
import binascii
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import sys
from urllib.parse import urlsplit

SEMVER_PATTERN = re.compile(
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)"
    r"(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*)?"
    r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$"
)
RFC3339_PATTERN = re.compile(
    r"^\d{4}-\d{2}-\d{2}[Tt]\d{2}:\d{2}:\d{2}(?:\.\d+)?"
    r"(?:[Zz]|[+-]\d{2}:\d{2})$"
)


class ManifestError(ValueError):
    """Raised when updater manifest input is invalid."""


def validate_version(version: str) -> str:
    if not version or version != version.strip():
        raise ManifestError("version must be a non-empty semver value without surrounding whitespace")
    if not SEMVER_PATTERN.fullmatch(version):
        raise ManifestError(f"version is not semver-like: {version!r}")
    return version


def validate_url(url: str) -> str:
    if not url or any(character.isspace() for character in url):
        raise ManifestError("url must be a non-empty HTTPS URL without whitespace")
    parts = urlsplit(url)
    if parts.scheme != "https" or not parts.hostname:
        raise ManifestError(f"url must be an absolute https:// URL: {url!r}")
    return url


def minisign_lines(encoded: str, what: str) -> list[str]:
    try:
        return base64.b64decode(encoded, validate=True).decode("utf-8").splitlines()
    except (binascii.Error, UnicodeDecodeError) as error:
        raise ManifestError(f"the {what} is not a base64 minisign file") from error


def minisign_key_id(lines: list[str], what: str, length: int) -> bytes:
    try:
        packet = base64.b64decode(lines[1], validate=True)
    except (IndexError, binascii.Error) as error:
        raise ManifestError(f"the {what} has no minisign key line") from error
    if len(packet) != length:
        raise ManifestError(f"the {what} has an unexpected length")
    return packet[2:10]


def check_signature(signature: str, public_key: str, version: str) -> None:
    signed = minisign_lines(signature, "signature")
    key = minisign_lines(public_key.strip(), "public key")
    if minisign_key_id(signed, "signature", 74) != minisign_key_id(key, "public key", 42):
        raise ManifestError("the signature was not made with the key of --public-key")
    comment = signed[2] if len(signed) > 2 else ""
    fields = comment.removeprefix("trusted comment: ").split("\t")
    if f"version:{version}" not in fields:
        raise ManifestError(f"the signature is not bound to version {version}")


def read_signature(sig_file: Path) -> str:
    try:
        raw = sig_file.read_bytes()
    except OSError as error:
        raise ManifestError(f"cannot read signature file {sig_file}: {error}") from error
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as error:
        raise ManifestError(f"signature file {sig_file} is not valid UTF-8") from error
    signature = text.strip()
    if not signature:
        raise ManifestError(f"signature file {sig_file} is empty")
    return signature


def normalize_pub_date(pub_date: str | None) -> str:
    if pub_date is None:
        now = datetime.now(timezone.utc).replace(microsecond=0)
        return now.isoformat().replace("+00:00", "Z")
    if not pub_date or pub_date != pub_date.strip():
        raise ManifestError("pub-date must be a non-empty RFC 3339 timestamp")
    if not RFC3339_PATTERN.fullmatch(pub_date):
        raise ManifestError(f"pub-date is not a valid RFC 3339 timestamp: {pub_date!r}")
    candidate = pub_date[:-1] + "+00:00" if pub_date[-1] in "Zz" else pub_date
    try:
        datetime.fromisoformat(candidate)
    except ValueError as error:
        raise ManifestError(f"pub-date is not a valid RFC 3339 timestamp: {pub_date!r}") from error
    return pub_date


def build_manifest(
    version: str,
    notes: str,
    url: str,
    signature: str,
    public_key: str,
    pub_date: str | None = None,
) -> dict[str, object]:
    if not signature or not signature.strip():
        raise ManifestError("signature must not be empty")
    validate_version(version)
    check_signature(signature.strip(), public_key, version)
    return {
        "version": version,
        "notes": notes,
        "pub_date": normalize_pub_date(pub_date),
        "platforms": {
            "windows-x86_64": {
                "signature": signature.strip(),
                "url": validate_url(url),
            }
        },
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True, help="release version (semver)")
    parser.add_argument("--notes", default="", help="release notes text")
    parser.add_argument("--url", required=True, help="HTTPS download URL for the installer")
    parser.add_argument("--sig-file", required=True, type=Path, help="Tauri signature file")
    parser.add_argument("--public-key", required=True, help="Tauri updater public key")
    parser.add_argument("--out", required=True, type=Path, help="output latest.json path")
    parser.add_argument("--pub-date", help="optional RFC 3339 publication timestamp")
    args = parser.parse_args(argv)

    try:
        signature = read_signature(args.sig_file)
        manifest = build_manifest(
            args.version,
            args.notes,
            args.url,
            signature,
            args.public_key,
            args.pub_date,
        )
    except ManifestError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1

    content = json.dumps(manifest, indent=2, ensure_ascii=False) + "\n"
    try:
        args.out.write_text(content, encoding="utf-8", newline="\n")
    except OSError as error:
        print(f"error: cannot write {args.out}: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
