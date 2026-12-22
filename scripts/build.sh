#!/bin/sh
# Browser files first (the Rust code needs their names), then the server as WebAssembly. Ends up in build/ and dist/site/.
set -e
cd "$(dirname "$0")/.."
. scripts/rust.sh
node scripts/assets.mjs
command -v worker-build >/dev/null || cargo install --locked --quiet worker-build@0.9.0
# FAST=1 skips the slow optimizing, for working on the site.
if [ -n "$FAST" ]; then worker-build --dev; else worker-build --release; fi
