#!/bin/sh
set -eu
cd "$(dirname "$0")/src-tauri"
../packaging/tunnel.sh mac
cargo build --locked --release
bundle=../QuickDrop.app
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp target/tunnel/cloudflared "$bundle/Contents/MacOS/cloudflared.new"
mv -f "$bundle/Contents/MacOS/cloudflared.new" "$bundle/Contents/MacOS/cloudflared"
cp target/tunnel/LICENSE "$bundle/Contents/Resources/cloudflared-LICENSE.txt"
cp target/release/quickdrop "$bundle/Contents/MacOS/QuickDrop.new"
mv -f "$bundle/Contents/MacOS/QuickDrop.new" "$bundle/Contents/MacOS/QuickDrop"
strip -x "$bundle/Contents/MacOS/QuickDrop"
sips -s format icns icons/icon.png --out "$bundle/Contents/Resources/QuickDrop.icns"
cat > "$bundle/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>app.quickdrop.notepad</string>
<key>CFBundleName</key><string>QuickDrop</string>
<key>CFBundleExecutable</key><string>QuickDrop</string>
<key>CFBundleIconFile</key><string>QuickDrop.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>13</string>
<key>CFBundleShortVersionString</key><string>0.2.0</string>
<key>NSLocalNetworkUsageDescription</key><string>QuickDrop discovers nearby laptops and shares notes and files with devices on your local network.</string>
<key>NSBonjourServices</key><array><string>_quickdrop._tcp</string></array>
</dict></plist>
PLIST
codesign --force --sign - "$bundle"
codesign --verify "$bundle"
