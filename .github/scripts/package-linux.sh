#!/usr/bin/env bash
# Builds modn and modn-desktop for Linux and writes the portable archive with
# its SHA-256 checksum into the folder of the first argument.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$1"
out=$(cd "$1" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$root"

cargo build --release --locked -p modn-cli
npm install --silent --prefix "$work/tauri-cli" --no-save '@tauri-apps/cli@2.13.0'
(cd apps/modn-desktop && "$work/tauri-cli/node_modules/.bin/tauri" build --ci --no-bundle -- --locked)

stage="$work/modn"
mkdir "$stage"
install -m 755 target/release/modn target/release/modn-desktop "$stage/"
install -m 644 LICENSE apps/modn-desktop/icons/icon.png "$stage/"
install -m 644 apps/modn-desktop/THIRD_PARTY_NOTICES.linux.md "$stage/THIRD_PARTY_NOTICES.md"
tar --create --gzip --owner=0 --group=0 --directory "$work" --file "$out/modn-linux-x64.tar.gz" modn
cd "$out"
sha256sum --binary modn-linux-x64.tar.gz | tee modn-linux-x64.tar.gz.sha256
