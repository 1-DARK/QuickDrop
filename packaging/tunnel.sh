#!/bin/sh
set -eu
cd "$(dirname "$0")/../src-tauri"
mkdir -p target/tunnel
cd target/tunnel
version=2026.12.2
base=https://github.com/cloudflare/cloudflared/releases/download/$version
verify() { echo "$1  $2" | shasum -a 256 -c -; }
case "$1" in
mac)
  test -f mac.tgz || curl -fsSL "$base/cloudflared-darwin-arm64.tgz" -o mac.tgz
  verify 9a01239dc2fbdb1af4b7ea7230db612069ae2e6a2ca4466ee70e18b04b7156e3 mac.tgz
  tar -xf mac.tgz cloudflared ;;
windows)
  test -f cloudflared.exe || curl -fsSL "$base/cloudflared-windows-amd64.exe" -o cloudflared.exe
  verify 6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264 cloudflared.exe ;;
*) exit 1 ;;
esac
test -f LICENSE || curl -fsSL "https://raw.githubusercontent.com/cloudflare/cloudflared/$version/LICENSE" -o LICENSE
