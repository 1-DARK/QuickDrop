#!/bin/sh
set -eu
cd "$(dirname "$0")"
./package-mac.sh
mkdir -p dist
stage=$(mktemp -d "$PWD/src-tauri/target/dmg.XXXXXX")
ditto QuickDrop.app "$stage/QuickDrop.app"
ln -s /Applications "$stage/Applications"
output="dist/QuickDrop-$(uname -m).dmg"
hdiutil create -ov -volname QuickDrop -srcfolder "$stage" -format UDZO "$output"
hdiutil verify "$output"
