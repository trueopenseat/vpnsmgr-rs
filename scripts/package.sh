#!/usr/bin/env bash
# Packages a release build: scripts/package.sh <target> <version>
# Expects target/<target>/release/vpnsmgr[.exe] and vpnsmgr-cli[.exe]; writes dist/vpnsmgr-<version>-<target>.{zip,tar.gz}.
set -euo pipefail
target="$1"; version="$2"
root="$(cd "$(dirname "$0")/.." && pwd)"
assets="$root/crates/vpnsmgr/assets"
bin_dir="$root/target/$target/release"
name="vpnsmgr-$version-$target"
dist="$root/dist"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$dist" "$work/$name"

case "$target" in
  *windows*)
    cp "$bin_dir/vpnsmgr.exe" "$bin_dir/vpnsmgr-cli.exe" "$work/$name/"
    cp "$root/README.md" "$root/LICENSE" "$root/NOTICE" "$work/$name/"
    (cd "$work" && 7z a -tzip -bso0 "$dist/$name.zip" "$name" || zip -qr "$dist/$name.zip" "$name")
    out="$dist/$name.zip"
    ;;
  *linux*)
    cp "$bin_dir/vpnsmgr" "$bin_dir/vpnsmgr-cli" "$work/$name/"
    cp "$assets/vpnsmgr.desktop" "$work/$name/org.trueopenseat.vpnsmgr.desktop"
    cp "$assets/icon.png" "$work/$name/org.trueopenseat.vpnsmgr.png"
    cp "$root/README.md" "$root/LICENSE" "$root/NOTICE" "$work/$name/"
    tar -C "$work" -czf "$dist/$name.tar.gz" "$name"
    out="$dist/$name.tar.gz"
    ;;
  *apple*)
    app="$work/$name/SoftEther Server Manager.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$bin_dir/vpnsmgr" "$app/Contents/MacOS/"
    # The command-line tool sits next to the app, to copy onto the PATH.
    cp "$bin_dir/vpnsmgr-cli" "$work/$name/"
    sed "s/@VERSION@/$version/g" "$assets/Info.plist" > "$app/Contents/Info.plist"
    iconset="$work/vpnsmgr.iconset"
    mkdir -p "$iconset"
    for s in 16 32 128 256 512; do
      sips -z $s $s "$assets/icon.png" --out "$iconset/icon_${s}x${s}.png" >/dev/null
      d=$((s * 2))
      if [ $d -le 512 ]; then
        sips -z $d $d "$assets/icon.png" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
      fi
    done
    iconutil -c icns "$iconset" -o "$app/Contents/Resources/vpnsmgr.icns"
    # Ad-hoc signature so Apple Silicon runs it; users still confirm on first open.
    codesign --force --deep --sign - "$app"
    cp "$root/README.md" "$root/LICENSE" "$root/NOTICE" "$work/$name/"
    tar -C "$work" -czf "$dist/$name.tar.gz" "$name"
    out="$dist/$name.tar.gz"
    ;;
  *) echo "unknown target $target" >&2; exit 1 ;;
esac
# Relative to the repository root, so Windows tools read it too.
echo "dist/$(basename "$out")"
