#!/bin/bash
# Runs inside the container or virtual machine, see e2e.sh.
set -u
export LANG=C.UTF-8 ROFINQ_TIMING=1
shots=$1 log=/tmp/rofinq.log failed=0
trap 'kill $(jobs -p) 2> /dev/null' EXIT
mkdir -p ~/.local/share/applications ~/.config/rofinq
printf '[Desktop Entry]\nType=Application\nName=Zzprobe\nIcon=utilities-terminal\nExec=foot -T Probe -a probe -o locked-title=yes sleep 1000\n' \
    > ~/.local/share/applications/zzprobe.desktop

# The same things in the words of each desktop.
if [ -n "${SWAYSOCK:-}" ]; then
    scale() { swaymsg -q output HEADLESS-1 scale "$1"; }
    workspace() { swaymsg -q workspace "$1"; }
    hide() { swaymsg -q move scratchpad; }
    focused() { swaymsg -t get_tree | jq -r '.. | objects | select(.focused == true and .pid) | .name'; }
else
    scale() { hyprctl -q eval "hl.monitor({ output = '', mode = 'preferred', position = 'auto', scale = $1 })"; }
    workspace() { hyprctl -q dispatch "hl.dsp.focus({ workspace = $1 })"; }
    hide() { hyprctl -q dispatch 'hl.dsp.window.move({ workspace = "special", follow = false })'; }
    focused() { hyprctl -j activewindow | jq -r .title; }
fi

check() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: expected '$2', got '$3'"; failed=1; fi; }
titles() { rofinq windows | cut -f3 | paste -sd' '; }
window() { foot -T "$1" -a "${2:-foot}" -o locked-title=yes sleep 1000 2> /dev/null & sleep .7; }
open() { rofinq "$@" 2>> $log & sleep .7; }
running() { pgrep -xc rofinq; }
keys() { fakekey "$@"; sleep .7; }
shot() { grim "$shots/$1.png"; }

fakekey wait & # A desktop always has a keyboard.
[ "$SCALE" = 1 ] || scale "$SCALE"
sleep 1
for title in Alpha Beta Gamma; do window $title; done
check "windows are listed, newest first" "Gamma Beta Alpha" "$(titles)"
open window; shot window; keys 28
check "Enter goes to the previous window" Beta "$(focused)"
check "which is then the first one" "Beta Gamma Alpha" "$(titles)"
open window; keys 30 38 25 28 # alp, Enter
check "search and focus" Alpha "$(focused)"
open window; keys 1
check "Escape keeps the current window" "Alpha 0" "$(focused) $(running)"
open window; open window
check "starting it again closes it" 0 "$(running)"

# The window is 620 wide and starts at 20% of the height.
row=$(awk "BEGIN { print int(180 + 124 * $SCALE) }")
open window; keys "@800,$row"
check "a click on a row picks it" Beta "$(focused)"
open window; keys @5,5
check "a click outside closes it" 0 "$(running)"

workspace 2; window Delta
check "windows on all workspaces are listed" 4 "$(rofinq windows | wc -l)"
open window; keys 30 38 25 28; sleep .5 # alp
check "a window on another workspace gets the focus" Alpha "$(focused)"
hide; sleep .5
check "a hidden window stays in the list" 1 "$(rofinq windows | grep -c Alpha)"
open window; keys 30 38 25 28; sleep .5 # alp
check "and comes back" Alpha "$(focused)"
open window; keys 34 30 50 42+111; sleep .5 # gam, Shift+Delete
check "Shift+Delete closes a window" 0 "$(rofinq windows | grep -c Gamma)"

window 'Evil $(id) "; {pid}'
printf '[keys.window]\n"F2" = { exec = "foot -T Custom -o locked-title=yes sh -c \\"sleep 1000\\" {title}", label = "Title" }\n' > ~/.config/rofinq/config.toml
open window; keys 18 47 23 38 60; sleep 1 # evil, F2
check "a custom command runs" Custom "$(focused)"
check "a hostile title stays one plain argument" 'Evil $(id) "; {pid}' \
    "$(tr '\0' '\n' < "/proc/$(pgrep -nf '^[^ ]*foot -T Custom')/cmdline" | tail -1)"
rm ~/.config/rofinq/config.toml

# Sway does not tell systemd about the screen, so rofinq has to. The container has no systemd.
systemctl --user unset-environment WAYLAND_DISPLAY 2> /dev/null
keys 125+32; shot drun # Meta+D
check "the shortcut opens drun" 1 "$(running)"
keys 44 44 25 28; sleep 1 # zzp
check "a launched application gets the focus" Probe "$(focused)"
open window drun; shot both; keys 25 19 24 48 28; sleep .5 # prob
check "window and drun together switch to it" "Probe 1" "$(focused) $(rofinq windows | grep -c Probe)"
printf alp | wl-copy > /dev/null 2>&1; sleep .3; open window; keys 29+47; keys 28 # Ctrl+V
check "paste" Alpha "$(focused)"
printf 'apple\nbanana\n' | rofinq stdin > /tmp/picked 2>> $log & sleep .7; keys 48 30 49 28 # ban
check "stdin prints the choice" banana "$(cat /tmp/picked)"
open run; keys 20 19 22 18 28 # true
check "run works" 0 "$(running)"

grep -E 'shown|rror|panic' $log | sed 's/^/      /'
exit $failed
