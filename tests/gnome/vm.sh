#!/bin/bash
# An Ubuntu 26.04 desktop in a virtual machine, for testing rofinq on GNOME.
# Needs Docker and KVM. Everything is in ~/.cache/rofinq-vm, about 10 GB.
# With VM=hyprland, it is Arch Linux with Hyprland, in ~/.cache/rofinq-hyprland-vm.
#
#   vm.sh create         download and install it, a few minutes
#   vm.sh start | stop   a start discards what the last run changed
#   vm.sh ssh [command]  run something in it
#   vm.sh copy <file>... copy files to its home folder
#   vm.sh key <key>...   press keys, named as in QEMU: key meta_l+k a ret
#   vm.sh click <x> <y>  click there, in pixels
#   vm.sh qmp <json>...  send any QEMU command
#   vm.sh shot <png>     take a screenshot
#   vm.sh view           print the address of a live view for the browser
set -eu

here=$(cd "$(dirname "$0")" && pwd)
cache=${XDG_CACHE_HOME:-$HOME/.cache}
case ${VM:-gnome} in
    gnome)
        dir=$cache/rofinq-vm name=rofinq-gnome-vm port=22226 view_port=22227
        image=ubuntu-26.04-server-cloudimg-amd64.img
        url=https://cloud-images.ubuntu.com/releases/26.04/release sums=SHA256SUMS
        user_data=$here/user-data shell=gnome-shell
        ;;
    hyprland)
        dir=$cache/rofinq-hyprland-vm name=rofinq-hyprland-vm port=22228 view_port=22229
        image=Arch-Linux-x86_64-cloudimg.qcow2
        url=https://geo.mirror.pkgbuild.com/images/latest sums=$image.SHA256
        user_data=$here/../tiling/user-data shell=Hyprland
        ;;
    *) echo "VM must be gnome or hyprland" >&2; exit 1 ;;
esac
ssh_options=(-i "$dir/key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null
    -o LogLevel=ERROR -o ConnectTimeout=3 -o BatchMode=yes)

in_docker() { docker run --rm --user "$(id -u):$(id -g)" -v "$dir:/vm" -w /vm "$@"; }

# Usage: run_vm <docker options> -- <qemu options>
run_vm() {
    local docker_options=()
    while [ "$1" != -- ]; do docker_options+=("$1"); shift; done
    shift
    in_docker --name $name --device /dev/kvm -p "127.0.0.1:$port:2222" \
        -p "127.0.0.1:$view_port:6080" "${docker_options[@]}" rofinq-qemu \
        sh -c 'websockify --web /usr/share/novnc 6080 localhost:5900 > /dev/null 2>&1 & exec "$@"' - \
        qemu-system-x86_64 -enable-kvm -cpu host -smp 6 -m 6G -vnc localhost:0,share=force-shared \
        -device virtio-vga,xres=1600,yres=900 -device virtio-tablet-pci -device virtio-keyboard-pci \
        -netdev user,id=net,hostfwd=tcp::2222-:22 -device virtio-net-pci,netdev=net \
        -qmp unix:/vm/qmp,server,nowait -serial file:/vm/serial.log "$@"
}

case ${1:-} in
    create)
        mkdir -p "$dir"
        docker build -q -t rofinq-qemu - < "$here/Dockerfile"
        cd "$dir"
        curl -fsSL $url/$sums | grep "[ *]$image\$" > sums
        sha256sum -c --status sums 2> /dev/null || curl -fL --no-progress-meter -o $image $url/$image
        sha256sum -c sums
        [ -f key ] || ssh-keygen -q -t ed25519 -N '' -C rofinq-vm -f key
        sed "s|@KEY@|$(cat key.pub)|" "$user_data" > user-data
        echo 'instance-id: rofinq' > meta-data
        in_docker rofinq-qemu genisoimage -quiet -o seed.iso -V cidata -J -r user-data meta-data
        rm -f base.qcow2
        in_docker rofinq-qemu qemu-img create -q -f qcow2 -b $image -F qcow2 base.qcow2 30G
        run_vm -- -drive file=base.qcow2,if=virtio,cache=unsafe -drive file=seed.iso,if=virtio,format=raw
        ;;
    start)
        cd "$dir"
        rm -f run.qcow2
        in_docker rofinq-qemu qemu-img create -q -f qcow2 -b base.qcow2 -F qcow2 run.qcow2
        run_vm -d -- -drive file=run.qcow2,if=virtio,cache=unsafe > /dev/null
        for _ in $(seq 90); do
            "$here/vm.sh" ssh pgrep -u tester -x $shell > /dev/null 2>&1 && exit
            sleep 1
        done
        echo "$shell did not start, see $dir/serial.log" >&2
        exit 1
        ;;
    stop) docker rm -f $name > /dev/null ;;
    ssh) shift; exec ssh "${ssh_options[@]}" -p $port tester@127.0.0.1 "$@" ;;
    copy) shift; exec scp -q "${ssh_options[@]}" -P $port "$@" tester@127.0.0.1: ;;
    qmp)
        shift
        python3 - "$dir/qmp" "$@" << 'PYTHON'
import json, socket, sys, time
connection = socket.socket(socket.AF_UNIX)
connection.connect(sys.argv[1])
replies = connection.makefile()
replies.readline()
for command in ['{"execute": "qmp_capabilities"}', *sys.argv[2:]]:
    connection.sendall(command.encode() + b"\n")
    while "event" in (reply := json.loads(replies.readline())):
        pass
    if "error" in reply:
        sys.exit(reply["error"]["desc"])
    time.sleep(0.03)
PYTHON
        ;;
    key)
        shift
        commands=()
        for chord in "$@"; do
            keys=$(sed 's/[^+]*/{"type": "qcode", "data": "&"}/g; s/+/, /g' <<< "$chord")
            commands+=("{\"execute\": \"send-key\", \"arguments\": {\"hold-time\": 20, \"keys\": [$keys]}}")
        done
        "$here/vm.sh" qmp "${commands[@]}"
        ;;
    click)
        # The screen is 1600x900, and QEMU counts to 32767 in both directions.
        move() { echo "{\"type\": \"abs\", \"data\": {\"axis\": \"$1\", \"value\": $2}}"; }
        button() { echo "{\"type\": \"btn\", \"data\": {\"button\": \"left\", \"down\": $1}}"; }
        send() { echo "{\"execute\": \"input-send-event\", \"arguments\": {\"events\": [$1]}}"; }
        "$here/vm.sh" qmp "$(send "$(move x $(($2 * 32767 / 1600))), $(move y $(($3 * 32767 / 900)))")" \
            "$(send "$(button true)")" "$(send "$(button false)")"
        ;;
    view) echo "http://127.0.0.1:$view_port/vnc.html?autoconnect=true&resize=scale&view_only=true" ;;
    shot)
        "$here/vm.sh" qmp '{"execute": "screendump", "arguments": {"filename": "/vm/shot.png", "format": "png"}}'
        cp "$dir/shot.png" "$2"
        ;;
    *) sed -n '2,16s/^# \{0,1\}//p' "$0"; exit 1 ;;
esac
