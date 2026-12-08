# QEMU for vm.sh, so that the host only needs Docker and KVM.
FROM debian:stable-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends qemu-system-x86 qemu-system-modules-opengl qemu-utils genisoimage novnc websockify \
    && rm -rf /var/lib/apt/lists/*
