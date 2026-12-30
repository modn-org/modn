#!/usr/bin/env bash
# Usage: sign-updater.sh <installer> <version> <url> <notes> <manifest>
#
# Signs a finished installer and writes the updater manifest beside it. Without
# MODN_UPDATER_PUBKEY and TAURI_SIGNING_PRIVATE_KEY it writes nothing.
set -euo pipefail

installer=$(realpath "$1")
version=$2
url=$3
notes=$4
manifest=$5

public_key=${MODN_UPDATER_PUBKEY:-}
private_key=${TAURI_SIGNING_PRIVATE_KEY:-}
if [[ -z "$public_key" && -z "$private_key" ]]; then
  echo "::notice::No updater key is configured. This build has no updater manifest."
  exit 0
fi
if [[ -z "$public_key" ]]; then
  echo "::error::TAURI_SIGNING_PRIVATE_KEY is set, but MODN_UPDATER_PUBKEY is not."
  exit 1
fi
if [[ -z "$private_key" ]]; then
  echo "::error::MODN_UPDATER_PUBKEY is set, but TAURI_SIGNING_PRIVATE_KEY is not."
  exit 1
fi

scripts=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
signer="$scripts/../updater-signer"
env -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PASSWORD \
  npm ci --prefix "$signer" --ignore-scripts --no-audit --no-fund
"$signer/node_modules/.bin/tauri" signer sign --app-version "$version" "$installer"

python3 "$scripts/build_updater_manifest.py" \
  --version "$version" \
  --notes "$notes" \
  --url "$url" \
  --sig-file "$installer.sig" \
  --public-key "$public_key" \
  --out "$manifest"
