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
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeName</key><string>QuickDrop selection</string>
<key>CFBundleTypeRole</key><string>Viewer</string>
<key>LSHandlerRank</key><string>Alternate</string>
<key>LSItemContentTypes</key><array><string>public.data</string><string>public.folder</string></array>
</dict></array>
<key>CFBundleVersion</key><string>18</string>
<key>CFBundleShortVersionString</key><string>0.2.5</string>
<key>NSLocalNetworkUsageDescription</key><string>QuickDrop discovers nearby laptops and shares notes and files with devices on your local network.</string>
<key>NSBonjourServices</key><array><string>_quickdrop._tcp</string></array>
</dict></plist>
PLIST
share="$bundle/Contents/PlugIns/QuickDropShare.appex"
mkdir -p "$share/Contents/MacOS"
cp ../packaging/share/Info.plist "$share/Contents/Info.plist"
MACOSX_DEPLOYMENT_TARGET=11.0 xcrun swiftc -O -application-extension -parse-as-library \
  -Xlinker -e -Xlinker _NSExtensionMain ../packaging/share/Share.swift \
  -o "$share/Contents/MacOS/QuickDropShare"
codesign --force --sign - --entitlements ../packaging/share/Share.entitlements "$share"
codesign --force --sign - "$bundle"
codesign --verify --deep --strict "$bundle"
