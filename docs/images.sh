#!/bin/bash
# Draws the pictures in docs/images again. Needs ffmpeg and a release build.
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT

# Arguments: name, theme, mode, and the part to keep as width:height:x:y
draw() {
    target/release/rofinq theme preview "$2" "$tmp/full.png" "$3" 2 > /dev/null
    ffmpeg -v error -y -i "$tmp/full.png" -vf "crop=$4" -frames:v 1 "docs/images/$1.png"
}
draw breeze-dark breeze-dark combi 1520:1200:520:220
draw breeze-light breeze-light drun 1520:1200:520:220
draw terminal terminal drun 1800:1160:380:220
draw breeze-compact breeze-compact drun 1160:1130:700:220
draw ubuntu ubuntu combi 1560:1260:500:220
draw ubuntu-compact ubuntu-compact drun 1200:1130:680:220
draw cyberpunk cyberpunk drun 1600:1200:480:220
draw monochrome monochrome drun 1680:1040:440:220
draw grid grid drun 1880:1020:340:220
draw dracula dracula drun 1520:1200:520:220
draw catppuccin-mocha catppuccin-mocha drun 1520:1200:520:220
draw catppuccin-latte catppuccin-latte drun 1520:1200:520:220
draw gruvbox gruvbox drun 1520:1200:520:220
draw tokyo-night tokyo-night drun 1520:1200:520:220
draw nord nord drun 1520:1200:520:220
draw solarized-dark solarized-dark drun 1520:1200:520:220
draw one-dark one-dark drun 1520:1200:520:220
draw kanagawa kanagawa drun 1520:1200:520:220
draw rose-pine rose-pine drun 1520:1200:520:220
