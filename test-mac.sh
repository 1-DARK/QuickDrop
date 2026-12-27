#!/bin/sh
set -eu
cd "$(dirname "$0")/src-tauri"
cargo test --locked
cargo build --locked --features smoke
swiftc -module-cache-path target/swift-cache smoke/phone.swift -o target/debug/phone-test
target/debug/quickdrop
