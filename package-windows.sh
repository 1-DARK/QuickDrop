#!/bin/sh
set -eu
cd "$(dirname "$0")"
mkdir -p dist
./packaging/tunnel.sh windows
cargo build --manifest-path src-tauri/Cargo.toml --locked --release --target x86_64-pc-windows-gnu
makensis packaging/windows.nsi
