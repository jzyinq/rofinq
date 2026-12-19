#!/bin/bash
# Draws the pictures in docs/images and site/img again. Needs ffmpeg and a release build.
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

# For the website: every layout in all colors. The same part of the screen, so that sizes
# compare, but a little higher for compact, because the next window is close below it.
mkdir -p site/img/looks
web() {
    target/release/rofinq theme preview "$2" "$tmp/full.png" "$3" 2 > /dev/null
    ffmpeg -v error -y -i "$tmp/full.png" -vf "crop=1680:1260:440:$4,scale=1260:-1:flags=lanczos" \
        -frames:v 1 -c:v libwebp -quality 82 "site/img/$1.webp"
}
for layout in classic compact rounded terminal; do
    top=220; [ $layout != compact ] || top=140
    for css in themes/colors/*.css; do
        colors=$(basename "$css" .css)
        look=$layout+$colors
        # One name is both.
        [ "$look" != terminal+terminal ] || look=terminal
        web "looks/$layout-$colors" "$look" drun $top
    done
done
web combi classic+breeze-dark combi 220
web kde classic+breeze-dark kde 220
web gnome rounded+ubuntu gnome 220
web run classic+breeze-dark run 220
web theme classic+breeze-dark theme 220
