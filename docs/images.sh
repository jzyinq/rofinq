#!/bin/bash
# Draws the pictures in docs/images again. Needs ffmpeg and a release build.
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
mkdir -p docs/images/layouts docs/images/colors

# Arguments: name, layout+colors, mode, the part to keep as width:height:x:y, and
# the scale if not 2
draw() {
    target/release/rofinq theme preview "$2" "$tmp/full.png" "$3" "${5:-2}" > /dev/null
    ffmpeg -v error -y -i "$tmp/full.png" -vf "crop=$4" -frames:v 1 "docs/images/$1.png"
}
draw breeze-dark classic combi 1520:1200:520:220
# For the README
draw rounded-catppuccin-mocha rounded+catppuccin-mocha drun 1560:1260:500:220
draw compact-gruvbox compact+gruvbox drun 1160:1100:700:220
draw classic-nord classic+nord drun 1520:1200:520:220
draw rounded-ubuntu rounded+ubuntu drun 1560:1260:500:220
draw terminal-terminal terminal drun 1800:1130:380:220
draw classic-breeze-light classic+breeze-light drun 1520:1200:520:220
draw layouts/classic classic drun 1520:1200:520:220
draw layouts/compact compact drun 1160:1130:700:220
draw layouts/rounded rounded drun 1560:1260:500:220
draw layouts/terminal terminal+breeze-dark drun 1800:1160:380:220
for colors in breeze-dark breeze-light ubuntu dracula catppuccin-mocha catppuccin-latte \
    gruvbox tokyo-night nord solarized-dark one-dark kanagawa rose-pine cyberpunk terminal \
    monochrome; do
    # Small, because they show as small pictures in a table
    draw "colors/$colors" "classic+$colors" drun 760:600:260:110 1
done
