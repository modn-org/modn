#!/usr/bin/env bash
# Signs a stand-in installer with a throwaway key, as the publish jobs do.
set -euo pipefail

scripts=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
signer="$scripts/../updater-signer"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

npm ci --prefix "$signer" --ignore-scripts --no-audit --no-fund
"$signer/node_modules/.bin/tauri" signer generate --ci -p throwaway -w "$work/key" >/dev/null
echo installer > "$work/setup.exe"
public_key=$(cat "$work/key.pub")
private_key=$(cat "$work/key")

sign() {
  env MODN_UPDATER_PUBKEY="$1" TAURI_SIGNING_PRIVATE_KEY="$2" \
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$3" \
    bash "$scripts/sign-updater.sh" "$work/setup.exe" 0.11.1-nightly.20261230.1 \
    https://example.com/setup.exe 'Modn nightly' "$work/latest.json"
}

refused() {
  if sign "$1" "$2" "$3" >"$work/log" 2>&1; then
    echo "not refused: $4"
    exit 1
  fi
  test ! -e "$work/latest.json"
  echo "ok: refuses $4"
}

sign '' '' '' >/dev/null
test ! -e "$work/latest.json"
echo 'ok: writes nothing without a key'
refused "$public_key" '' '' 'a public key alone'
refused '' "$private_key" throwaway 'a private key alone'
refused "$public_key" "$private_key" other 'a wrong password'
sign "$public_key" "$private_key" throwaway >/dev/null
test "$(jq -r '.platforms["windows-x86_64"].signature' "$work/latest.json")" = "$(cat "$work/setup.exe.sig")"
test "$(jq -r .version "$work/latest.json")" = 0.11.1-nightly.20261230.1
echo 'ok: signs the installer and writes its manifest'
