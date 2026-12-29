#!/bin/sh
# Native Ubuntu 24.04 x86-64 build. No root privileges needed to package.
set -eu
cd "$(dirname "$0")"
if [ "$(uname -sm)" != 'Linux x86_64' ]; then
  echo 'Build the Linux package on an x86-64 Linux host.' >&2
  exit 1
fi
version=$(python3 -c 'import json; print(json.load(open("src-tauri/tauri.conf.json"))["version"])')
./packaging/tunnel.sh linux
cargo build --locked --release --manifest-path src-tauri/Cargo.toml
mkdir -p dist
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
root="$stage/quickdrop"
bin="$root/usr/lib/quickdrop"
install -Dm755 src-tauri/target/release/quickdrop "$bin/quickdrop"
strip --strip-unneeded "$bin/quickdrop"
install -m755 src-tauri/target/tunnel/cloudflared "$bin/cloudflared"
install -Dm644 src-tauri/target/tunnel/LICENSE "$root/usr/share/doc/quickdrop/cloudflared-LICENSE"
mkdir -p "$root/usr/bin" "$root/DEBIAN" "$stage/debian"
ln -s ../lib/quickdrop/quickdrop "$root/usr/bin/quickdrop"
install -Dm644 src-tauri/icons/icon.png "$root/usr/share/icons/hicolor/128x128/apps/quickdrop.png"
install -Dm644 packaging/quickdrop.desktop "$root/usr/share/applications/quickdrop.desktop"
desktop-file-validate "$root/usr/share/applications/quickdrop.desktop"
# Derive library versions from the actual binary and host distribution.
printf 'Source: quickdrop\n\nPackage: quickdrop\nArchitecture: amd64\n' > "$stage/debian/control"
libs=$(cd "$stage" && dpkg-shlibdeps -O -e"$bin/quickdrop")
case "$libs" in shlibs:Depends=?*) ;; *) echo 'Missing runtime dependencies' >&2; exit 1 ;; esac
cat > "$root/DEBIAN/control" <<EOF
Package: quickdrop
Version: $version
Section: net
Priority: optional
Architecture: amd64
Maintainer: QuickDrop <1-DARK@users.noreply.github.com>
Homepage: https://github.com/1-DARK/QuickDrop
Depends: ${libs#shlibs:Depends=}, ca-certificates
Description: Share notes, files and folders between laptops and phones
EOF
out=dist/QuickDrop-linux-amd64.deb
dpkg-deb --root-owner-group --build "$root" "$out"
test "$(dpkg-deb -f "$out" Version)" = "$version"
dpkg-deb -x "$out" "$stage/verify"
for exe in quickdrop cloudflared; do
  cmp "$bin/$exe" "$stage/verify/usr/lib/quickdrop/$exe"
done
(cd dist && sha256sum QuickDrop-linux-amd64.deb > QuickDrop-linux-amd64.deb.sha256)
