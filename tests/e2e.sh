#!/bin/bash
# End-to-end test in a headless KWin with its own D-Bus and home directory, so
# nothing reaches the real desktop. Needs kwin, kdialog, spectacle and wl-clipboard.
# Usage: cargo build --release --bins --examples && [SCALE=1.5] tests/e2e.sh [screenshot dir]
set -u
if [ -z "${ROFINQ_E2E:-}" ]; then
    export ROFINQ_E2E=1 SHOTS=${1:-}
    exec dbus-run-session -- "$0" 2> /dev/null
fi

bin=$(cd "$(dirname "$0")/.." && pwd)/target/release
tmp=$(mktemp -d)
# Services that D-Bus starts carry ROFINQ_E2E_SERVICE. They would outlive the test, and
# keep its output open.
services() {
    for dir in /proc/[0-9]*; do
        tr '\0' '\n' < "$dir/environ" 2> /dev/null | grep -qx ROFINQ_E2E_SERVICE=1 && echo "${dir#/proc/}"
    done
}
trap 'kill $(jobs -p) $(services) 2> /dev/null; sleep .3; rm -rf "$tmp"' EXIT
export HOME=$tmp ROFINQ_SOCKET=$tmp/socket XDG_CONFIG_HOME=$tmp/config XDG_DATA_HOME=$tmp/data
export XDG_STATE_HOME=$tmp/state XDG_CACHE_HOME=$tmp/cache XDG_CURRENT_DESKTOP=KDE LANG=C.UTF-8
unset DISPLAY
# Otherwise they start with the environment of the real desktop, and show up there.
dbus-update-activation-environment HOME XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME \
    XDG_CACHE_HOME XDG_CURRENT_DESKTOP LANG DISPLAY= WAYLAND_DISPLAY=rofinq-test \
    QT_QPA_PLATFORM=wayland ROFINQ_E2E_SERVICE=1
mkdir -p "$tmp"/{bin,config/rofinq,data/applications}
printf '[General]\nColorScheme=BreezeDark\n[Icons]\nTheme=breeze-dark\n' > "$tmp/config/kdeglobals"

# The real systemd-run would start apps on the real desktop.
cat > "$tmp/bin/systemd-run" << 'SHIM'
#!/bin/bash
while [ "$1" != -- ]; do shift; done
shift
"$@" > /dev/null 2>&1 &
SHIM
# Stands in for a terminal, and is the first one rofinq looks for.
cat > "$tmp/bin/xdg-terminal-exec" << 'SHIM'
#!/bin/bash
exec kdialog --title Terminal --msgbox "$*"
SHIM
chmod +x "$tmp"/bin/*
export PATH=$tmp/bin:$PATH

cat > "$tmp/data/applications/probe.desktop" << APP
[Desktop Entry]
Type=Application
Name=Zzprobe
Icon=utilities-terminal
Exec=kdialog --title Probe --msgbox "100%% \\\\\$HOME" %U
APP

# Software rendering keeps the test independent of the GPU driver.
export __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json
export LIBGL_ALWAYS_SOFTWARE=1 QT_QUICK_BACKEND=software
KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 kwin_wayland --virtual --no-lockscreen \
    --width 1600 --height 900 --socket rofinq-test > /dev/null &
export WAYLAND_DISPLAY=rofinq-test QT_QPA_PLATFORM=wayland
for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/rofinq-test" ] && break; sleep .1; done
sleep 1
[ -z "${SCALE:-}" ] || kscreen-doctor "output.1.scale.$SCALE" > /dev/null
for title in Alpha Beta Gamma; do kdialog --title $title --msgbox $title > /dev/null & sleep .7; done
sleep 1.5
export ROFINQ_TIMING=1

failed=0
check() { if [ "$2" = "$3" ]; then echo "ok    $1"; else echo "FAIL  $1: expected '$2', got '$3'"; failed=1; fi; }
current() { "$bin/rofinq" windows | head -1 | cut -f3 | sed 's/ — .*//'; }
open() { "$bin/rofinq" "$@" 2>> "$tmp/log" & sleep .5; }
running() { pgrep -cxf "$bin/rofinq (.* )?(window|drun|run|kde|power|stdin|theme)( .*)?"; }
second() { "$bin/rofinq" windows | sed -n 2p | cut -f3; }
keys() { "$bin/examples/fakekey" "$@"; sleep .6; }
shot() { [ -z "$SHOTS" ] || { sleep .3; spectacle -b -n -f -o "$SHOTS/$1.png"; sleep .3; }; }

open window; shot window; keys 28
check "Enter goes to the previous window" Beta "$(current)"
open window; keys 30 38 25 28 # alp, Enter
check "search, then Enter at once" Alpha "$(current)"
open window; keys 1
check "Escape keeps the current window" Alpha "$(current)"
open window; open drun; shot drun; keys 44 44 25 28 # zzp
sleep .7
check "switch to drun and launch, new window gets focus" Probe "$(current)"
check "Exec arguments arrive intact" '100% $HOME' "$(tr '\0' '\n' < "/proc/$(pgrep -nx kdialog)/cmdline" | tail -1)"
check "launch is remembered" 1 "$(grep -c '"probe"' "$tmp/state/rofinq/drun-history.json")"

count=$(pgrep -cx kdialog); open; keys 44 44 25 28; sleep .7 # zzp
check "without a mode, it launches applications" "$((count + 1))" "$(pgrep -cx kdialog)"
before=$(second); open; keys 28
check "and switches windows" "$before" "$(current)"
open window; keys 42+111; sleep .3 # Shift+Delete on the previous one
open drun; keys 44 44 25 42+28; sleep .7 # zzp, Shift+Enter
check "Shift+Enter launches in a terminal" Terminal "$(current)"
open window; keys 103 42+111 # Up, Shift+Delete
check "Shift+Delete closes the window" 0 "$("$bin/rofinq" windows | grep -c Terminal)"
printf '[keys.window]\n"ctrl+k" = "close"\n"Shift+Delete" = "none"\n' > "$tmp/config/rofinq/config.toml"
open window; keys 103 42+111 1
check "a default key can be turned off" 1 "$("$bin/rofinq" windows | grep -c Probe)"
open window; keys 103 29+37 # Up, Ctrl+K
check "a configured key works" 0 "$("$bin/rofinq" windows | grep -c Probe)"

printf '[keys.window]\n"F2" = { exec = "kdialog --title Custom --msgbox {title}", label = "Show title" }\n"Ctrl+I" = { exec = "/usr/bin/true" }\n' > "$tmp/config/rofinq/config.toml"
kdialog --title 'Evil $(id) "; {pid}' --msgbox x > /dev/null & sleep .7
open window; keys 103; shot legend; keys 60; sleep .7 # Up, F2
check "a custom command runs" Custom "$(current)"
argument=$(tr '\0' '\n' < "/proc/$(pgrep -nx kdialog)/cmdline" | tail -1 | sed 's/ — .*//')
check "a hostile title stays one plain argument" 'Evil $(id) "; {pid}' "$argument"

printf '#!/bin/bash\nexec kdialog --title "Ran $#" --msgbox x\n' > "$tmp/bin/zzrun"; chmod +x "$tmp/bin/zzrun"
open run; shot run; keys 44 44 19 22 28; sleep .7 # zzru
check "run starts a program" "Ran 0" "$(current)"
open run; keys 44 44 19 22 49 57 30 57 48 28; sleep .7 # zzrun a b
check "run passes typed arguments" "Ran 2" "$(current)"
check "run remembers both" 2 "$(grep -o zzrun "$tmp/state/rofinq/run-history.json" | wc -l)"

# Stand in for the real programs, which take long to start. They show what they got.
for name in systemsettings kinfocenter kcmshell6; do
    printf '#!/bin/bash\nexec kdialog --title "%s $*" --msgbox x\n' $name > "$tmp/bin/$name"; chmod +x "$tmp/bin/$name"
done
open kde; shot kde; keys 19 18 32 31 35 23 33 20 28; sleep .7 # redshift
check "kde finds a page by its keywords" "systemsettings kcm_nightlight" "$(current)"
open window drun kde; keys 24 25 18 49 34 38; shot kde-combi; keys 28; sleep .7 # opengl
check "kde opens Info Center in a list with others" "kinfocenter kcm_egl" "$(current)"
check "kde remembers both" 2 "$(grep -o '"kcm_[a-z]*"' "$tmp/state/rofinq/kde-history.json" | sort -u | wc -l)"

printf '[keys.window]\n"Enter" = "explode"\n' > "$tmp/config/rofinq/config.toml"
before=$(second)
open window; shot error; keys 28
check "a broken config still leaves Enter working" "$before" "$(current)"

rm "$tmp/config/rofinq/config.toml"
before=$(current); open window
check "rofinq runs while it is open" 1 "$(running)"
open window
check "starting it again closes it" 0 "$(running)"
check "and keeps the current window" "$before" "$(current)"
for _ in 1 2 3 4 5; do "$bin/rofinq" window 2>> "$tmp/log" & done; sleep 1
check "five starts at once leave one open" 1 "$(running)"
keys 1
check "Escape ends the process" 0 "$(running)"

# The window is 620 wide and starts at 20% of the height.
middle=$(awk "BEGIN { print int(800 / ${SCALE:-1}) }"); top=$(awk "BEGIN { print int(180 / ${SCALE:-1}) }")
before=$(second); open window; keys "@$middle,$((top + 124))"
check "a click on a row picks it" "$before" "$(current)"
open window; keys "@$middle,$((top + 25))"
check "a click on the search field does nothing" 1 "$(running)"
keys "@5,5"
check "a click outside closes" 0 "$(running)"

printf 'alp\nha' | wl-copy; open window; keys 29+47; shot paste; keys 14 14 28 # Ctrl+V, Backspace
check "paste, then edit" Alpha "$(current)"

before=$(second); open window drun; shot combi; keys 28
check "window drun starts like the window switcher" "$before" "$(current)"
open window drun; keys 30 38 25 28 # alp
check "window drun switches to a window" Alpha "$(current)"
count=$(pgrep -cx kdialog); open window drun; keys 44 44 25; shot combi-search; keys 42+111; keys 28; sleep .7 # zzp
check "window drun launches an app, and Shift+Delete does nothing to it" "$((count + 1)) Probe" "$(pgrep -cx kdialog) $(current)"
open window drun; keys 25 19 24 48 42+111; sleep .3 # prob, Shift+Delete
check "window drun ranks the open window first, with its own keys" "$count" "$(pgrep -cx kdialog)"
open window; open window drun; keys 1
check "a single mode switches to several" 0 "$(running)"
open window drun; open window drun
check "the same modes again close it" 0 "$(running)"
check "an unknown mode is an error" 1 "$("$bin/rofinq" window nope 2>&1 | grep -c 'unknown mode "nope"')"

open drun; open window; before=$(second); keys 28
check "after drun, window still starts on the previous window" "$before" "$(current)"

cat > "$tmp/config/rofinq/config.toml" << 'TOML'
[modes.power]
icon = "system-shutdown"
items = [
    { title = "Lock", exec = "kdialog --title Locked --msgbox 'a b'" },
    { title = "Log out", subtitle = "Ends the session", icon = "system-log-out" },
    "Plain",
]
[modes.dynamic]
list = "printf 'one\\n{\"title\": \"two\", \"subtitle\": \"second\", \"value\": \"2; id\"}\\n'"
[modes.broken]
list = "sh -c 'echo oops >&2; exit 1'"
[keys.dynamic]
Enter = { exec = "kdialog --title Chosen --msgbox {value}", label = "Choose" }
TOML
open power; shot power; keys 38 24 46 28; sleep .7 # loc
check "a custom mode runs its item" Locked "$(current)"
open dynamic; shot dynamic; keys 20 17 24 28; sleep .7 # two
check "a custom mode from a command" "Chosen" "$(current)"
check "passes the value as one argument" "2; id" "$(tr '\0' '\n' < "/proc/$(pgrep -nx kdialog)/cmdline" | tail -1)"
open window power; keys 38 24 46 23; keys 14 28; sleep .7 # loc
check "a custom mode in a list with windows" Locked "$(current)"
open broken window; shot broken; before=$(second); keys 28
check "a broken custom mode does not stop the others" "$before" "$(current)"

pick() { { printf 'apple\nbanana\n{"title": "Cherry", "value": "c  3"}\n' | "$bin/rofinq" --prompt "Fruit?" stdin; echo "exit $?"; } > "$tmp/picked" 2>> "$tmp/log" & sleep .5; }
pick; shot stdin; keys 46 35 18 28 # che
check "stdin prints the choice" "c  3 exit 0" "$(paste -sd' ' "$tmp/picked")"
pick; keys 1
check "stdin reports Escape" "exit 1" "$(cat "$tmp/picked")"
pick; open window
check "another mode replaces stdin" "exit 1 1" "$(cat "$tmp/picked") $(running)"
keys 1
rm "$tmp/config/rofinq/config.toml"

themes=$tmp/config/rofinq/themes; mkdir -p "$themes" "$tmp/config/rofinq/colors"
config=$tmp/config/rofinq/config.toml
# The one in use comes first, and the selected one shows at once. rofinq theme has
# two lists: Enter on a layout goes on to the colors, and Enter there saves both.
open theme; shot themes; keys 108 28 # Down, Enter
check "Enter on a layout goes on to the colors" "1 none" "$(running) $(cat "$config" 2>/dev/null || echo none)"
keys 108; shot theme-preview; keys 28 # Down, Enter
check "Enter on colors saves both and closes" '0 colors = "breeze-light"|layout = "compact"' "$(running) $(paste -sd'|' "$config")"
open theme; keys 108 108 28 108 1 # Down ×2, Enter, Down, Escape
check "Escape saves nothing" '0 colors = "breeze-light"|layout = "compact"' "$(running) $(paste -sd'|' "$config")"
open theme colors; keys 108 28 # Down, Enter
check "theme colors has only colors" 'colors = "breeze-dark"|layout = "compact"' "$(paste -sd'|' "$config")"
open theme colors; open theme layout
check "and theme layout replaces it" 1 "$(running)"
keys 1
printf '# Mine\n[keys.window]\nF3 = "close"\n' > "$config"
printf ':root { --accent: red; }\nrow { colour: red; }\n' > "$tmp/config/rofinq/colors/bad.css"
open theme colors; keys 48 30 32 28 # bad, Enter
check "broken colors are not saved, and rofinq stays open" "1 0" "$(running) $(grep -c colors "$config")"
keys 14 14 14 49 24 19 32 28 # Backspace ×3, nord, Enter
check "the rest of the config stays" 'colors = "nord"|# Mine|[keys.window]|F3 = "close"' "$(paste -sd'|' "$config")"
rm "$tmp/config/rofinq/colors/bad.css"
echo 'theme = "catppuccin-mocha"' > "$config"
open theme; keys 28 28 # Enter, Enter
check "Enter twice keeps the look of an old theme" 'colors = "catppuccin-mocha"|layout = "rounded"' "$(paste -sd'|' "$config")"
echo 'theme = "terminal"' > "$config"
open theme colors; keys 28 # Enter
check "theme colors keeps the layout of an old theme" 'colors = "terminal"|layout = "terminal"' "$(paste -sd'|' "$config")"
echo 'theme = "mine"' > "$config"
printf ':root { --accent: #ff0000; }\nlist { columns: 3; rows: 4; }\nrow { border-left: 4px solid orange; }\n' > "$themes/mine.css"
open drun; keys 15 108; shot theme; keys 1
printf 'row {\n  colour: red;\n}\n' > "$themes/mine.css"
before=$(second); open window; shot broken-theme; keys 28
check "a broken theme falls back to the default" "$before" "$(current)"
check "theme preview names the line" 1 "$("$bin/rofinq" theme preview mine "$tmp/x.png" 2>&1 | grep -c 'mine.css:2')"

grep -E 'shown|rror|panic' "$tmp/log" | sed 's/^/      /'
exit $failed
