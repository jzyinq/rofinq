#!/bin/bash
# End-to-end test on Sway, in a container, or on Hyprland, in a virtual machine.
# Sway needs Docker. Hyprland needs KVM too, and `VM=hyprland tests/gnome/vm.sh create` once.
# Usage: cargo build --release --bins --examples && tests/tiling/e2e.sh sway|hyprland [screenshot dir]
# SCALE=1.5 tests a scaled screen. KEEP=1 uses a virtual machine that already runs.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
release=$here/../../target/release
shots=${2:-}

case ${1:-} in
    sway)
        docker build -q -t rofinq-sway - < "$here/Dockerfile" > /dev/null
        work=$(mktemp -d)
        trap 'rm -rf "$work"' EXIT
        mkdir "$work/shots"
        cp "$release/rofinq" "$release/examples/fakekey" "$here/sway.conf" "$here/checks.sh" "$work"
        failed=0
        docker run --rm --init --network none --user "$(id -u):$(id -g)" -v "$work:/work" \
            -e SCALE="${SCALE:-1}" rofinq-sway bash -c '
                export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run PATH=/work:$PATH
                mkdir -p -m700 $HOME $XDG_RUNTIME_DIR
                export WLR_BACKENDS=headless WLR_RENDERER=pixman
                sway -c /work/sway.conf 2> /tmp/sway.log &
                for _ in $(seq 50); do ls $XDG_RUNTIME_DIR/sway-ipc.* > /dev/null 2>&1 && break; sleep .1; done
                export SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*) WAYLAND_DISPLAY=wayland-1
                bash /work/checks.sh /work/shots' || failed=1
        [ -z "$shots" ] || cp "$work"/shots/* "$shots"
        exit $failed
        ;;
    hyprland)
        export VM=hyprland
        vm() { "$here/../gnome/vm.sh" "$@"; }
        if [ -z "${KEEP:-}" ]; then
            trap 'vm stop' EXIT
            vm start
        fi
        vm copy "$release/rofinq" "$release/examples/fakekey" "$here/checks.sh" "$here/hyprland.lua"
        failed=0
        # Hyprland writes a new config when it misses one, so stop it first.
        vm ssh "sudo systemctl stop getty@tty1; while pgrep -x Hyprland; do sleep .2; done
            sudo install rofinq fakekey /usr/local/bin/
            rm -rf .config/hypr shots /run/user/1000/hypr/*; mkdir -p .config/hypr shots
            cp hyprland.lua .config/hypr/; sudo systemctl start getty@tty1; sleep 5
            export XDG_CURRENT_DESKTOP=Hyprland WAYLAND_DISPLAY=wayland-1 SCALE=${SCALE:-1}
            export HYPRLAND_INSTANCE_SIGNATURE=\$(ls /run/user/1000/hypr)
            bash checks.sh ~/shots" || failed=1
        [ -z "$shots" ] || vm ssh 'tar -C shots -c .' | tar -C "$shots" -x
        exit $failed
        ;;
    *) sed -n '2,6s/^# //p' "$0"; exit 1 ;;
esac
