#!/usr/bin/env bash
# Packages a built yap into a release asset, and prints the asset's path.
#
#   packaging/package.sh linux <binary>  <asset-stem> <out-dir>   -> <asset-stem>.tar.gz
#   packaging/package.sh macos <yap.app> <asset-stem> <out-dir>   -> <asset-stem>.zip (yap.app)
#
# Tauri builds both: `tauri build --no-bundle` makes the Linux binary, which carries the Claude Code
# plugin itself; `tauri build --bundles app` the macOS bundle, with the plugin inside. Runs the
# binary's `--version` first, as the smoke test.
# The release workflow calls this; run it locally to check an asset by hand.
set -euo pipefail

if [[ $# -ne 4 ]]; then
    echo "usage: $0 linux <binary> | macos <yap.app>, then <asset-stem> <out-dir>" >&2
    exit 2
fi
platform=$1 built=$2 stem=$3 out=$4
root=$(cd "$(dirname "$0")/.." && pwd)

mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case $platform in
linux)
    "$built" --version >&2
    dir="$work/$stem"
    mkdir -p "$dir"
    install -m 755 "$built" "$dir/yap"
    install -m 644 "$root/packaging/linux/yap.desktop" "$root/README.md" "$root/LICENSE-MIT" "$dir/"
    # The `hicolor` theme's layout, so install.sh copies the tree as it is.
    mkdir -p "$dir/icons"
    cp -R "$root/packaging/icons/hicolor" "$dir/icons/"
    asset="$out/$stem.tar.gz"
    tar -C "$work" -czf "$asset" "$stem"
    ;;
macos)
    "$built/Contents/MacOS/yap" --version >&2
    cp -R "$built" "$work/yap.app"
    install -m 644 "$root/LICENSE-MIT" "$work/yap.app/Contents/Resources/"
    # Ad-hoc signature (no Developer ID): seals the bundle so Gatekeeper sees one consistent app.
    if command -v codesign >/dev/null; then
        codesign --force --deep --sign - "$work/yap.app"
    fi
    asset="$out/$stem.zip"
    rm -f "$asset"
    if command -v ditto >/dev/null; then
        ditto -c -k --keepParent "$work/yap.app" "$asset"
    else
        (cd "$work" && zip -qry "$asset" yap.app)
    fi
    ;;
*)
    echo "unknown platform: $platform" >&2
    exit 2
    ;;
esac

echo "$asset"
