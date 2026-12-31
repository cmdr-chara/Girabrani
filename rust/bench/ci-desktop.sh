#!/usr/bin/env bash
# Build packages only. The signed update manifest is created offline after review.
set -euo pipefail
cd "$(dirname "$0")/.."
python=${1:-python3}
if [[ -z "${GIRABRANI_YOUTUBE_CLIENT_ID:-}" && -z "${GIRABRANI_YOUTUBE_EMBED_CLIENT_SECRET:-}" ]]; then
    echo "::warning::No desktop OAuth configuration. This package is for testing only. Configure the desktop client and rerun before publishing."
    export GIRABRANI_UPDATE_PUBKEY="$(tail -1 bench/girabrani-update.pub | tr -d '\r')"
    exec "$python" bench/setup.py
fi
exec "$python" bench/setup.py --stable
