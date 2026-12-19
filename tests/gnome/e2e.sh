#!/bin/bash
# End-to-end test in a real Ubuntu desktop with GNOME. Needs `vm.sh create` once.
# Usage: cargo build --release && tests/gnome/e2e.sh [screenshot dir]
# With KEEP=1, it uses a VM that you have just started, and leaves it running. Open
# the address from `vm.sh view` to watch.
set -u
here=$(cd "$(dirname "$0")" && pwd)
shots=${1:-}
vm() { "$here/vm.sh" "$@"; }
if [ -z "${KEEP:-}" ]; then
    trap 'vm stop' EXIT
    vm start || exit 1
fi

cat > /tmp/rofinq-gnome-setup.sh << 'SETUP'
export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus
sudo install -m755 ~/rofinq /usr/local/bin/
keys=org.gnome.settings-daemon.plugins.media-keys
path=/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings
all=
bind() { # name, key, command
    all="$all, '$path/$1/'"
    gsettings set $keys.custom-keybinding:$path/$1/ name "$1"
    gsettings set $keys.custom-keybinding:$path/$1/ binding "$2"
    gsettings set $keys.custom-keybinding:$path/$1/ command "sh -c '$3 2>> /tmp/log'"
}
bind window '<Super>u' 'ROFINQ_TIMING=1 rofinq window'
bind drun '<Super>j' 'ROFINQ_TIMING=1 rofinq drun'
bind both '<Super>k' 'ROFINQ_TIMING=1 rofinq window drun'
bind gnome '<Super>i' 'ROFINQ_TIMING=1 rofinq gnome'
bind pick '<Super>y' '(printf "apple\nbanana\n" | rofinq stdin; echo "exit $?") > /tmp/picked'
gsettings set $keys custom-keybindings "[${all#, }]"
mkdir -p ~/.local/share/applications
printf '[Desktop Entry]\nType=Application\nName=Zzprobe\nExec=zenity --info --title Probe --text x\n' \
    > ~/.local/share/applications/zzprobe.desktop
# Opens a window, as an application of its own.
cat > ~/open << 'OPEN'
systemd-run --user -q zenity --info --title "$1" --text "$1"
sleep 1.5
OPEN
chmod +x ~/open
SETUP
vm copy "$here/../../target/release/rofinq" /tmp/rofinq-gnome-setup.sh
rm /tmp/rofinq-gnome-setup.sh
vm ssh bash rofinq-gnome-setup.sh
sleep 8 # GNOME is still busy.

failed=0
check() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: expected '$2', got '$3'"; failed=1; fi; }
session='export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus XDG_CURRENT_DESKTOP=ubuntu:GNOME WAYLAND_DISPLAY=wayland-0 XDG_RUNTIME_DIR=/run/user/1000;'
run() { vm ssh "$session $*"; }
windows() { run rofinq windows | cut -f3; }
current() { windows | head -1; }
running() { run 'pgrep -xc rofinq'; }
keys() { vm key "$@"; sleep .8; }
shot() { [ -z "$shots" ] || vm shot "$shots/$1.png"; }

# Without the extension
keys meta_l+j; shot drun
check "drun opens" 1 "$(running)"
keys esc
check "Escape closes it" 0 "$(running)"
keys meta_l+j; keys meta_l+j
check "the shortcut closes it as well" 0 "$(running)"
keys meta_l+j; vm click 1500 700; sleep .8
check "a click outside closes it" 0 "$(running)"
keys meta_l+y; keys b a n ret
check "stdin prints the choice" "banana exit 0" "$(run paste -sd"' '" /tmp/picked)"
keys meta_l+k; shot no-extension; keys esc
check "window asks for the extension" 1 "$(run 'rofinq windows 2>&1' | grep -c install-gnome-extension)"

run rofinq install-gnome-extension > /dev/null
run rofinq install-gnome-extension > /dev/null
vm ssh sudo systemctl restart gdm
sleep 15
check "the extension runs after a login" ACTIVE "$(run gnome-extensions info rofinq@jzyinq.github.io | sed -n 's/.*State: //p')"

for title in Alpha Beta Gamma; do run ./open $title; done
check "windows are listed, newest first" "Gamma Beta Alpha" "$(windows | paste -sd' ')"
keys meta_l+u; shot window; keys ret
check "Enter goes to the previous window" Beta "$(current)"
keys meta_l+u; keys a l p ret
check "search and focus" Alpha "$(current)"
keys meta_l+u; keys esc
check "Escape keeps the current window" Alpha "$(current)"
keys meta_l+h
check "a minimized window stays in the list" 3 "$(windows | wc -l)"
keys meta_l+u; keys a l p ret
check "and comes back" Alpha "$(current)"
keys meta_l+shift+pgdn; sleep 1; keys meta_l+pgup; sleep 1
keys meta_l+u; keys a l p ret; sleep 1
check "a window on another workspace gets the focus" Alpha "$(current)"
keys meta_l+shift+pgup; sleep 1
keys meta_l+u; keys g a m shift+delete
check "Shift+Delete closes a window" "Alpha Beta" "$(windows | paste -sd' ')"
keys meta_l+j; keys z z p ret; sleep 1.5; shot launched
check "a launched application gets the focus" Probe "$(current)"
keys meta_l+k; shot both; keys p r o b e ret
check "window and drun together" "Probe" "$(current)"
check "and it was not started twice" 1 "$(windows | grep -c Probe)"

keys meta_l+i; shot gnome; keys w a l l p a p e r ret; sleep 2
settings() { run 'pgrep -af "^/usr/bin/gnome-control-center"' | cut -d/ -f4-; }
check "gnome finds a page by its keywords" "gnome-control-center background" "$(settings)"
run pkill -x gnome-control-c; sleep 1
keys meta_l+i; keys u b u n t u spc d o c k ret; sleep 3; shot gnome-extension
check "gnome opens the settings of an extension" "Ubuntu Dock" "$(current)"

vm ssh cat /tmp/log | grep -E 'shown|rror|panic' | sed 's/^/      /'
exit $failed
