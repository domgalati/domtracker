#!/bin/bash
# Knulli / PortMaster launcher for DomTracker on TrimUI Brick (1024x768) & ARM64 handhelds.
progdir="$(dirname "$(readlink -f "$0")")/domtracker"
cd "$progdir" || exit 1
export HOME="$progdir"
export DOMTRACKER_WIDTH=1024
export DOMTRACKER_HEIGHT=768
./domtracker-aarch64 > log.txt 2>&1
sync
