#!/bin/sh
set -eu
cd "$(dirname "$0")"
if [ "${1:-}" != --from-bundle ]; then ./package-mac.sh; fi
codesign --verify --deep --strict QuickDrop.app
mkdir -p dist
stage=$(mktemp -d "$PWD/src-tauri/target/dmg.XXXXXX")
trap 'rm -rf "$stage"' EXIT
ditto QuickDrop.app "$stage/QuickDrop.app"
ln -s /Applications "$stage/Applications"
output="dist/QuickDrop-$(uname -m).dmg"
hdiutil create -ov -volname QuickDrop -srcfolder "$stage" -format UDZO "$output"
hdiutil verify "$output"
