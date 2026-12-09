#!/usr/bin/env bash
# Install the pinned iiif-sw browser client (Service Worker, register.js, WASM
# bundle) into web/, where the server serves it at /iiif-wasm/. The client is
# built and released by https://github.com/davidschober/iiif-sw.
#
#   scripts/fetch-client.sh                          # the pinned release
#   scripts/fetch-client.sh ~/iiif-sw/dist/iiif-sw-0.2.1-dev.tar.gz   # a local build
#
# Updating the client: change the three CLIENT_* values below (they are in the
# iiif-sw release notes). A download that doesn't match the sha256 is refused.
set -euo pipefail
cd "$(dirname "$0")/.."

CLIENT_VERSION=0.2.2
CLIENT_SHA256=c3764c54454ec385a256e5749b7e3cb29dcbab1c0bb4600f23f6bf4c740693f5
CLIENT_URL="https://github.com/davidschober/iiif-sw/releases/download/v$CLIENT_VERSION/iiif-sw-$CLIENT_VERSION.tar.gz"

LOCAL=${1:-}
mkdir -p cache/iiif-sw
if [ -n "$LOCAL" ]; then
  ARCHIVE=$LOCAL
else
  ARCHIVE="cache/iiif-sw/iiif-sw-$CLIENT_VERSION.tar.gz"
  [ -f "$ARCHIVE" ] || curl -fsSL "$CLIENT_URL" -o "$ARCHIVE"
  if command -v sha256sum >/dev/null; then SUM=$(sha256sum "$ARCHIVE" | cut -d' ' -f1); else SUM=$(shasum -a 256 "$ARCHIVE" | cut -d' ' -f1); fi
  if [ "$SUM" != "$CLIENT_SHA256" ]; then
    rm -f "$ARCHIVE"
    echo "iiif-sw $CLIENT_VERSION: sha256 $SUM, expected $CLIENT_SHA256" >&2
    exit 1
  fi
fi

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
tar -xzf "$ARCHIVE" -C "$STAGE"
rm -rf web/pkg web/sw.js web/register.js web/VERSION
cp -R "$STAGE/iiif-wasm/sw.js" "$STAGE/iiif-wasm/register.js" "$STAGE/iiif-wasm/pkg" "$STAGE/iiif-wasm/VERSION" web/
echo "installed iiif-sw client $(cat web/VERSION) into web/"
