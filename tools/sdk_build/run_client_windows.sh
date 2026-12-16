#!/bin/sh
# Launch the mingw-cross-built Windows Crysis client under Wine through
# gamescope at 1080p (no scaling), mirroring run_client_linux.sh.
#
# Layout expected (see build_win_client.sh):
#   $WINRUN/Bin64/{Crysis.exe,*.dll} + mingw runtime DLLs
#   $WINRUN/Game -> game data tree
#   $WINRUN/engine.cfg with sys_dll_game=CryGame.dll
#
# Usage: run_client_windows.sh [winrun] [extra Crysis.exe args...]
# Environment:
#   WINRUN          run directory (default /mnt/hdd/Games/ce2sdk-work/winrun)
#   WINE_BIN        wine-plus dir (default .../wine-12.0-rc2.../bin)
#   WINEPREFIX      default /mnt/hdd/Games/ce2sdk-work/wineprefix12
#   CRYSIS_WIDTH/HEIGHT  default 1920x1080
set -eu
WINRUN=${1:-${WINRUN:-/mnt/hdd/Games/ce2sdk-work/winrun}}
[ $# -gt 0 ] && [ -d "$1" ] && shift || true
WINE_BIN=${WINE_BIN:-/mnt/hdd/Games/game-crysis-(2.0.0.7)/wine-12.0-rc2-staging-tkg-amd64-wow64/bin}
export PATH="$WINE_BIN:$PATH"
export WINEPREFIX=${WINEPREFIX:-/mnt/hdd/Games/ce2sdk-work/wineprefix12}
export WINEARCH=win64
WIDTH=${CRYSIS_WIDTH:-1920}
HEIGHT=${CRYSIS_HEIGHT:-1080}

# Containers where /tmp/.X11-unix is owned by a foreign uid: private socket dir.
if [ -z "${CRYSIS_IN_GAMESCOPE_NS:-}" ] && [ -d /tmp/.X11-unix ]; then
    _x11_owner=$(stat -c %u /tmp/.X11-unix 2>/dev/null || printf "")
    if [ -n "$_x11_owner" ] && [ "$_x11_owner" != "$(id -u)" ] && [ "$_x11_owner" != "0" ]; then
        export CRYSIS_IN_GAMESCOPE_NS=1
        exec unshare -rm sh -c 'mount -t tmpfs -o mode=1777 tmpfs /tmp/.X11-unix || exit 1; exec "$@"' sh "$0" "$@"
    fi
fi

cd "$WINRUN"
exec gamescope -W "$WIDTH" -H "$HEIGHT" -w "$WIDTH" -h "$HEIGHT" -S fit -m 1 -- \
    wine Bin64/Crysis.exe +r_Fullscreen 0 +r_Width "$WIDTH" +r_Height "$HEIGHT" -DX9 "$@"
