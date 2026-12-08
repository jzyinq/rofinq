# GNOME

rofinq works on GNOME 50, and is tested with Ubuntu 26.04. Everything but the window
switcher works right away.

## The window switcher

GNOME does not let programs see other windows, so rofinq brings a small extension:

```
rofinq install-gnome-extension
```

Then log out and in again. The extension also keeps rofinq out of the dock. After an
update of rofinq, run the command again.

While it is on, every program you run can list, focus and close windows through it, and
read their titles. GNOME normally prevents that, so do not install it if this matters to
you. Sandboxed Flatpak apps have no access by default.

To remove it:

```
gnome-extensions uninstall rofinq@jzyinq.github.io
```

## A shortcut

1. Open **Settings > Keyboard > View and Customize Shortcuts > Custom Shortcuts**.
2. Add one with the command `rofinq window drun`, and choose a key.

Or in a terminal, here with Super+K. This replaces custom shortcuts that you already
have, so use Settings in that case:

```sh
keys=org.gnome.settings-daemon.plugins.media-keys
path=/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/rofinq/
gsettings set $keys.custom-keybinding:$path name rofinq
gsettings set $keys.custom-keybinding:$path command 'rofinq window drun'
gsettings set $keys.custom-keybinding:$path binding '<Super>k'
gsettings set $keys custom-keybindings "['$path']"
```

Custom shortcuts cannot use the Super key alone, which opens the overview.

## Differences from Plasma

- The font and icons come from GNOME's settings.
- rofinq is a normal window here, so it closes when another window gets the focus.
- Over a fullscreen application, the top bar and the dock appear while rofinq is open.
