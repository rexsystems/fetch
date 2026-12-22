#!/bin/sh
set -e
cd "$(dirname "$0")/.."
. scripts/rust.sh
cargo test --quiet --workspace --lib --tests
