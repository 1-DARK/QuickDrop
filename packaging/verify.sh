#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
archive_tool=${SEVENZIP:-7zz}
mac="dist/QuickDrop-$(uname -m).dmg"
win=dist/QuickDrop-Setup-x64.exe
target=src-tauri/target/x86_64-pc-windows-gnu/release
helper=src-tauri/target/tunnel/cloudflared
binary="$target/quickdrop.exe"
if [ "${QUICKDROP_RELEASE:-0}" = 1 ]; then
  helper=QuickDrop.app/Contents/MacOS/cloudflared
  binary=src-tauri/target/signed-quickdrop.exe
  codesign --verify --strict -R='anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists' QuickDrop.app
  codesign --verify --strict "$mac"
  xcrun stapler validate QuickDrop.app
  xcrun stapler validate "$mac"
  spctl --assess --type execute QuickDrop.app
  osslsigncode verify -in "$binary"
  osslsigncode verify -in "$win"
fi
codesign --verify --deep --strict QuickDrop.app
"$archive_tool" x -sns- -so "$mac" QuickDrop.app/Contents/MacOS/QuickDrop | cmp - QuickDrop.app/Contents/MacOS/QuickDrop
"$archive_tool" x -sns- -so "$mac" QuickDrop.app/Contents/MacOS/cloudflared | cmp - "$helper"
"$archive_tool" t "$win"
"$archive_tool" x -so "$win" cloudflared.exe | cmp - src-tauri/target/tunnel/cloudflared.exe
"$archive_tool" x -so "$win" QuickDrop.exe | cmp - "$binary"
"$archive_tool" x -so "$win" WebView2Loader.dll | cmp - "$target/WebView2Loader.dll"
(
  cd dist
  shasum -a 256 QuickDrop-linux-amd64.deb QuickDrop-linux-amd64.AppImage | cmp - linux.sha256
  shasum -a 256 "$(basename "$mac")" "$(basename "$win")" > SHA256SUMS
  cat linux.sha256 >> SHA256SUMS
  shasum -a 256 -c SHA256SUMS
)
