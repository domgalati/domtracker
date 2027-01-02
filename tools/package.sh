#!/bin/bash
# Packs a built program for download into dist/release.
# File names carry no version: the README links to them in whichever release is latest.
#   tools/package.sh linux|brick path/to/domtracker
#   tools/package.sh portmaster path/to/domtracker   (aarch64. Makes a folder in dist/portmaster instead)
#   tools/package.sh windows path/to/domtracker.exe path/to/SDL2.dll
#   tools/package.sh macos path/to/domtracker path/to/SDL2.framework   (on a Mac)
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
cp -R "$root/docs/images" "$app/docs/"   # the README and the manual both show them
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
  portmaster)
    # The folder to submit to PortMaster, laid out as its CONTRIBUTING.md asks. See tools/portmaster/SUBMITTING.md
    port="$root/dist/portmaster/domtracker"
    rm -rf "$port"
    mkdir -p "$port/domtracker/licenses"
    for file in DomTracker.sh README.md port.json gameinfo.xml screenshot.png; do
      install -m 644 "$root/tools/portmaster/$file" "$port/$file"
    done
    install -m 755 "$bin" "$port/domtracker/domtracker.aarch64"
    install -m 644 "$root/LICENSE" "$port/domtracker/licenses/LICENSE.domtracker.txt"
    install -m 644 "$root/licenses/BRAIDS.txt" "$port/domtracker/licenses/LICENSE.mutable-instruments.txt"
    find "$port" -type f -exec ls -l {} +
    exit
    ;;
  windows)
    cp "$bin" "$app/domtracker.exe"
    cp "$3" "$app/SDL2.dll"
    cp "$root/licenses/SDL2.txt" "$app/licenses/"
    zip="$out/domtracker-windows-x86_64.zip"
    rm -f "$zip"
    (cd "$stage" && 7z a -tzip "$(cygpath -w "$zip")" domtracker > /dev/null)
    ;;
  macos)
    contents="$app/DomTracker.app/Contents"
    mkdir -p "$contents/MacOS" "$contents/Frameworks"
    install -m 755 "$bin" "$contents/MacOS/domtracker"
    ditto "$3" "$contents/Frameworks/SDL2.framework"
    cp "$root/licenses/SDL2.txt" "$app/licenses/"
    version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml")"
    # Apple only takes plain numbers here, so 0.9.0-beta.3 becomes 0.9.0
    sed "s/@VERSION@/${version%%-*}/" "$root/tools/macos/Info.plist" > "$contents/Info.plist"
    plutil -lint "$contents/Info.plist"
    # Signed without an Apple developer account: enough to run, but macOS warns on first open
    codesign --force --sign - "$app/DomTracker.app"
    codesign --verify --deep --strict "$app/DomTracker.app"
    zip="$out/domtracker-macos.zip"
    rm -f "$zip"
    ditto -c -k --keepParent "$app" "$zip"
    ;;
  *) echo "unknown package: $kind" >&2; exit 1 ;;
esac
ls -l "$out"
