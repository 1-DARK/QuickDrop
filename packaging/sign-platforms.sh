#!/bin/bash
# Signs previously built artifacts. Do not run Cargo/npm with publisher secrets.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${MAC_CERT_P12_B64:?Developer ID Application certificate required}"
: "${MAC_CERT_PASSWORD:?Certificate password required}"
: "${MAC_SIGN_IDENTITY:?Developer ID Application identity required}"
: "${APPLE_API_KEY_P8_B64:?App Store Connect team API key required}"
: "${APPLE_KEY_ID:?App Store Connect key id required}"
: "${APPLE_ISSUER_ID:?App Store Connect issuer required}"
: "${WIN_CERT_PFX_B64:?Authenticode certificate required}"
: "${WIN_CERT_PASSWORD:?Authenticode password required}"
[[ "$MAC_SIGN_IDENTITY" == 'Developer ID Application: '* ]] || exit 1
umask 077
work=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/qd-sign.XXXXXXXX")
keychain="$work/publisher.keychain-db"
cleanup() {
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT
printf %s "$MAC_CERT_P12_B64" | base64 -D > "$work/mac.p12"
printf %s "$APPLE_API_KEY_P8_B64" | base64 -D > "$work/notary.p8"
printf %s "$WIN_CERT_PFX_B64" | base64 -D > "$work/windows.pfx"
printf %s "$WIN_CERT_PASSWORD" > "$work/password"
unset MAC_CERT_P12_B64 APPLE_API_KEY_P8_B64 WIN_CERT_PFX_B64 WIN_CERT_PASSWORD
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$work/mac.p12" -k "$keychain" -P "$MAC_CERT_PASSWORD" -T /usr/bin/codesign
unset MAC_CERT_PASSWORD
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
unset password
sign_mac() {
  codesign --force --keychain "$keychain" --timestamp --options runtime --sign "$MAC_SIGN_IDENTITY" "$1"
}
notarize() {
  xcrun notarytool submit "$1" --key "$work/notary.p8" --key-id "$APPLE_KEY_ID" \
    --issuer "$APPLE_ISSUER_ID" --wait --timeout 20m --output-format json | jq -e '.status == "Accepted"'
  xcrun stapler staple "$2"
  xcrun stapler validate "$2"
}
codesign --force --keychain "$keychain" --timestamp --options runtime --sign "$MAC_SIGN_IDENTITY" \
  --entitlements packaging/share/Share.entitlements QuickDrop.app/Contents/PlugIns/QuickDropShare.appex
sign_mac QuickDrop.app/Contents/MacOS/cloudflared
sign_mac QuickDrop.app
ditto -c -k --keepParent QuickDrop.app "$work/QuickDrop.zip"
notarize "$work/QuickDrop.zip" QuickDrop.app
./package-dmg.sh --from-bundle
mac=dist/QuickDrop-arm64.dmg
sign_mac "$mac"
notarize "$mac" "$mac"
hdiutil verify "$mac"

sign_windows() {
  osslsigncode sign -pkcs12 "$work/windows.pfx" -readpass "$work/password" -h sha256 \
    -ts https://timestamp.digicert.com -in "$1" -out "$2"
  osslsigncode verify -in "$2"
}
sign_windows src-tauri/target/x86_64-pc-windows-gnu/release/quickdrop.exe "$work/app.exe"
mv "$work/app.exe" src-tauri/target/signed-quickdrop.exe
makensis -DPUBLISHER_SIGNED packaging/windows.nsi
sign_windows dist/QuickDrop-Setup-x64.exe "$work/setup.exe"
mv "$work/setup.exe" dist/QuickDrop-Setup-x64.exe
