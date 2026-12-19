# GNOME

![rofinq on Ubuntu 26.04, with open windows and applications in one list](images/gnome.jpg)

rofinq works on GNOME 50, and is tested with Ubuntu 26.04.

| Mode | |
|---|---|
| `gnome`, for [GNOME's settings](configuration.md#gnome-settings) | Works right away |
| `drun`, `run`, `stdin` and [your own](configuration.md#your-own-modes) | Work right away |
| `window` | Needs the extension below |

## Set it up

1. [Install rofinq](../README.md#install).
2. For the window switcher, run this, then log out and in again:

   ```
   rofinq install-gnome-extension
   ```

3. In **Settings > Keyboard > View and Customize Shortcuts > Custom Shortcuts**, add a
   shortcut with the command `rofinq window drun`, and choose a key such as Super+K.

Custom shortcuts cannot use the Super key alone, which opens the overview.

## The window switcher

GNOME does not let programs see other windows, so rofinq brings a small GNOME Shell
extension. With it, `rofinq window` works as on Plasma:

- Windows are in the order you last used them, with minimized ones and those on other
  workspaces.
- Enter switches to a window, also on another workspace. Shift+Delete closes it.
- rofinq does not appear in the dock.

Without the extension, `rofinq` and `rofinq window drun` show applications only, and
`rofinq window` a notification. Both tell you what to run.

**After an update of rofinq,** run `rofinq install-gnome-extension` again, and log out
and in.

**Privacy:** while the extension is on, every program you run can use it to read window
titles, and to focus and close windows. GNOME normally prevents that. Sandboxed Flatpak
apps have no access by default. If this matters to you, leave the extension out.

**To remove it:**

```
gnome-extensions uninstall rofinq@jzyinq.github.io
```

## A shortcut from the terminal

This opens rofinq with Super+K. It replaces custom shortcuts that you already have, so
use Settings in that case.

```sh
keys=org.gnome.settings-daemon.plugins.media-keys
path=/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/rofinq/
gsettings set $keys.custom-keybinding:$path name rofinq
gsettings set $keys.custom-keybinding:$path command 'rofinq window drun'
gsettings set $keys.custom-keybinding:$path binding '<Super>k'
gsettings set $keys custom-keybindings "['$path']"
```

## Differences from Plasma

- The font and icons come from GNOME's settings.
- rofinq is a normal window here, so it closes when another window gets the focus.
- Over a fullscreen application, the top bar and the dock appear while rofinq is open.

## Problems

- **The window switcher still asks for the extension:** log out and in once more, then
  look at `gnome-extensions info rofinq@jzyinq.github.io`. It should say `ACTIVE`.
- **Another GNOME version:** GNOME only loads extensions that name its version, and this
  one names 50. The other modes may still work, but that is untested.
