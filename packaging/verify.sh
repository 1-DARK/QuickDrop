#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
archive_tool=${SEVENZIP:-7zz}
mac="dist/QuickDrop-$(uname -m).dmg"
win=dist/QuickDrop-Setup-x64.exe
target=src-tauri/target/x86_64-pc-windows-gnu/release
codesign --verify --deep --strict QuickDrop.app
"$archive_tool" x -sns- -so "$mac" QuickDrop.app/Contents/MacOS/QuickDrop | cmp - QuickDrop.app/Contents/MacOS/QuickDrop
"$archive_tool" x -sns- -so "$mac" QuickDrop.app/Contents/MacOS/cloudflared | cmp - src-tauri/target/tunnel/cloudflared
"$archive_tool" t "$win"
"$archive_tool" x -so "$win" cloudflared.exe | cmp - src-tauri/target/tunnel/cloudflared.exe
"$archive_tool" x -so "$win" QuickDrop.exe | cmp - "$target/quickdrop.exe"
"$archive_tool" x -so "$win" WebView2Loader.dll | cmp - "$target/WebView2Loader.dll"
(cd dist && shasum -a 256 "$(basename "$mac")" "$(basename "$win")" > SHA256SUMS && shasum -a 256 -c SHA256SUMS)
