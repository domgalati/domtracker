#!/bin/bash
# Packs a built program for download into dist/release.
# File names carry no version: the README links to them in whichever release is latest.
#   tools/package.sh linux|brick path/to/domtracker
#   tools/package.sh windows path/to/domtracker.exe path/to/SDL2.dll
set -euo pipefail

kind="$1" bin="$2"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/dist/release"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
app="$stage/domtracker"
mkdir -p "$out" "$app/licenses" "$app/docs"
cp "$root/LICENSE" "$root/README.md" "$root/CHANGELOG.md" "$app/"
cp "$root/docs/MANUAL.md" "$app/docs/"
cp "$root/licenses/BRAIDS.txt" "$app/licenses/"

case "$kind" in
  linux)
    install -m 755 "$bin" "$app/domtracker"
    tar -C "$stage" -czf "$out/domtracker-linux-x86_64.tar.gz" domtracker
    ;;
  brick)
    install -m 755 "$bin" "$app/domtracker-aarch64"
    install -m 755 "$root/tools/brick/DomTracker.sh" "$stage/DomTracker.sh"
    zip="$out/domtracker-trimui-brick.zip"
    rm -f "$zip"
    (cd "$stage" && zip -qr "$zip" DomTracker.sh domtracker)
    ;;
  windows)
    cp "$bin" "$app/domtracker.exe"
    cp "$3" "$app/SDL2.dll"
    cp "$root/licenses/SDL2.txt" "$app/licenses/"
    zip="$out/domtracker-windows-x86_64.zip"
    rm -f "$zip"
    (cd "$stage" && 7z a -tzip "$(cygpath -w "$zip")" domtracker > /dev/null)
    ;;
  *) echo "unknown package: $kind" >&2; exit 1 ;;
esac
ls -l "$out"
