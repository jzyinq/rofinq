#!/bin/bash
# Makes the Meta key open rofinq instead of Plasma's application launcher.
#
#   meta-key.sh on    Meta opens `rofinq window drun`, Alt+F1 the launcher
#   meta-key.sh off   Meta and Alt+F1 open the launcher, as Plasma has it by default
set -eu

meta=16777250 alt_f1=150994992 # Qt's key codes
name=rofinq-meta.desktop
file=${XDG_DATA_HOME:-$HOME/.local/share}/applications/$name

call() { busctl --user call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel "$@" > /dev/null; }
# Usage: set_keys <component> <action> [key]...
set_keys() {
    local action=("$1" "$2" "$1" "$2") keys=()
    shift 2
    for key in "$@"; do keys+=(4 "$key" 0 0 0); done
    call setForeignShortcutKeys 'asa(ai)' 4 "${action[@]}" $# "${keys[@]}"
}

case ${1:-} in
    on)
        mkdir -p "${file%/*}"
        printf '%s\n' '[Desktop Entry]' Type=Application 'Name=rofinq (Meta key)' \
            'Exec=rofinq window drun' NoDisplay=true StartupNotify=false \
            X-KDE-GlobalAccel-CommandShortcut=true > "$file"
        set_keys plasmashell "activate application launcher" $alt_f1
        call doRegister as 4 $name _launch rofinq rofinq
        # 6: the shortcut is active from now on, and these keys replace saved ones.
        call setShortcutKeys 'asa(ai)u' 4 $name _launch rofinq rofinq 1 4 $meta 0 0 0 6
        ;;
    off)
        set_keys $name _launch
        call unregister ss $name _launch
        rm -f "$file"
        set_keys plasmashell "activate application launcher" $alt_f1 $meta
        ;;
    *)
        sed -n '2,5s/^# \{0,1\}//p' "$0"
        exit 1
        ;;
esac
