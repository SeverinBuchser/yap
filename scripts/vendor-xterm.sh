#!/usr/bin/env bash
# Copies xterm.js and its addons from node_modules into ui/vendor/xterm, so the page loads them
# with no build step. Run it after `npm install` changes their versions in package.json, and
# commit the result.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
src="$root/node_modules/@xterm"
dest="$root/ui/vendor/xterm"

rm -rf "$dest"
mkdir -p "$dest"
cp "$src/xterm/lib/xterm.js" "$src/xterm/css/xterm.css" "$src/xterm/LICENSE" "$dest/"
for addon in fit search webgl unicode11; do
    cp "$src/addon-$addon/lib/addon-$addon.js" "$dest/"
done
echo "vendored xterm.js $(node -p "require('$src/xterm/package.json').version") into ui/vendor/xterm"
