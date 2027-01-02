#!/bin/bash

XDG_DATA_HOME=${XDG_DATA_HOME:-$HOME/.local/share}

if [ -d "/opt/system/Tools/PortMaster/" ]; then
  controlfolder="/opt/system/Tools/PortMaster"
elif [ -d "/opt/tools/PortMaster/" ]; then
  controlfolder="/opt/tools/PortMaster"
elif [ -d "$XDG_DATA_HOME/PortMaster/" ]; then
  controlfolder="$XDG_DATA_HOME/PortMaster"
else
  controlfolder="/roms/ports/PortMaster"
fi

source $controlfolder/control.txt
[ -f "${controlfolder}/mod_${CFW_NAME}.txt" ] && source "${controlfolder}/mod_${CFW_NAME}.txt"
get_controls

GAMEDIR="/$directory/ports/domtracker"
BINARY="domtracker.${DEVICE_ARCH}"

cd "$GAMEDIR" || exit 1
> "$GAMEDIR/log.txt" && exec > >(tee "$GAMEDIR/log.txt") 2>&1

export XDG_CONFIG_HOME="$GAMEDIR/conf"
export SDL_GAMECONTROLLERCONFIG="$sdl_controllerconfig"
export DOMTRACKER_WIDTH="$DISPLAY_WIDTH"
export DOMTRACKER_HEIGHT="$DISPLAY_HEIGHT"

$ESUDO chmod +x "$GAMEDIR/$BINARY"

# Only for the SELECT + START force-quit. DomTracker reads the pad itself, and -x would
# add a virtual pad beside it, so that every press arrived twice.
$GPTOKEYB2 "$BINARY" &
pm_platform_helper "$GAMEDIR/$BINARY"
./"$BINARY"

pm_finish
