#!/usr/bin/env bash
# Packages a built yap into a release asset, and prints the asset's path.
#
#   packaging/package.sh macos <yap.app> <asset-stem> <out-dir>   -> <asset-stem>.zip (yap.app)
#
# `tauri build --bundles app` makes the macOS bundle, with the Claude Code plugin inside. Runs the
# binary's `--version` first, as the smoke test.
# The release workflow calls this; run it locally to check an asset by hand.
set -euo pipefail

if [[ $# -ne 4 ]]; then
    echo "usage: $0 macos <yap.app> <asset-stem> <out-dir>" >&2
    exit 2
fi
platform=$1 built=$2 stem=$3 out=$4
root=$(cd "$(dirname "$0")/.." && pwd)

mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case $platform in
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
