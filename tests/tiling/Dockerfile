# Sway without a screen or GPU, for e2e.sh.
FROM archlinux:base
# Docker does not start programs with extra capabilities, and Sway works without.
# There is no systemd to start programs with, so rofinq has to do it itself.
RUN pacman -Syu --noconfirm --needed sway foot grim wl-clipboard fontconfig libxkbcommon ttf-dejavu breeze-icons hicolor-icon-theme jq procps-ng \
    && rm -rf /var/cache/pacman/pkg/* \
    && setcap -r /usr/bin/sway \
    && rm /usr/bin/systemd-run \
    && touch /rofinq-test
