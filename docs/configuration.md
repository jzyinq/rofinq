# Configuration

Everything is optional. rofinq reads `~/.config/rofinq/config.toml` each time it
opens, so changes apply at once. If there is a mistake in it, rofinq uses the defaults
and shows what is wrong.

What to show is not a setting but an argument, such as `rofinq window drun`. That way
every shortcut can show something else.

## The Meta key

Plasma opens its Application Launcher with the Meta key. To open rofinq instead, go to
**System Settings > Keyboard > Shortcuts**:

1. Search for **Activate Application Launcher** and remove **Meta**. Alt+F1 still opens
   it.
2. Select your rofinq command, or add one with **Add New > Command or Script**, and
   press Meta alone as its key.
3. Choose **Apply**.

To go back, remove Meta from rofinq, and reset **Activate Application Launcher** to its
default.

A script does the same, with a shortcut of its own for `rofinq window drun`. It is
tested with Plasma 6.8:

```
contrib/meta-key.sh on
contrib/meta-key.sh off
```

The `.deb` and `.rpm` packages put it in `/usr/share/doc/rofinq/contrib/`.

`off` gives the launcher its default keys, Meta and Alt+F1. It does not touch a shortcut
that you made in System Settings, so use one way or the other.

## Sway and Hyprland

Add a shortcut to the config of your desktop. For Sway, in `~/.config/sway/config`:

```
bindsym Mod4+space exec rofinq window drun
```

For Hyprland, in `~/.config/hypr/hyprland.lua`, or in `hyprland.conf` for older versions:

```lua
hl.bind("SUPER + SPACE", hl.dsp.exec_cmd("rofinq window drun"))
```

```
bind = SUPER, SPACE, exec, rofinq window drun
```

## Settings

These go at the top of the file, above any `[keys…]` section.

| Setting | Default | |
|---|---|---|
| `layout` | `"classic"` | Also built in: `"compact"`, `"rounded"` and `"terminal"`. Or [your own](theming.md#your-own): the name of a file in `~/.config/rofinq/layouts/` without `.css`, or a path |
| `colors` | `"breeze-dark"` | See [all of them](theming.md#colors). Or your own in `~/.config/rofinq/colors/`, or a path |
| `theme` | none | [Your own CSS](theming.md#your-own) on top of the layout and colors: a file in `~/.config/rofinq/themes/` without `.css`, or a path. `rofinq theme` sets the other two for you |
| `icon_theme` | your desktop's | The folder name of an icon theme |
| `scale_from_height` | none | Makes everything larger on big screens. Set it to the height of a screen where the size is right, such as `1080`: one of 1440 then shows everything 1.33 times as large. Smaller screens do not change. It is the height after your desktop's scaling, or the width if the screen is upright |
| `terminal` | the first one found | The command that runs something in a terminal, such as `["konsole", "--hold", "-e"]` |
| `extra_path` | `["~/.local/bin"]` | Folders to search for programs, in addition to `$PATH` |

## Keys

Every mode has its own section. These are the defaults:

```toml
[keys.window]
"Enter" = "focus"
"Shift+Delete" = "close"

[keys.drun]
"Enter" = "launch"
"Shift+Enter" = "launch-in-terminal"

[keys.run]
"Enter" = "run"
"Shift+Enter" = "run-in-terminal"

[keys.kde]
"Enter" = "open"

[keys.gnome]
"Enter" = "open"

[keys.theme]
"Enter" = "apply"
```

You only need to write what you change. `"none"` turns a key off.

With several modes in one list, each row has the keys of its own mode. A click does
the same as Enter.

**Names:** letters, digits, `F1` to `F12`, `Enter`, `Tab`, `Space`, `Delete`,
`Backspace`, `Insert`, `Home`, `End`, `PageUp`, `PageDown`, `Left` and `Right`. Put
`Ctrl`, `Alt`, `Shift` or `Meta` in front, joined with `+`. Letters and digits need
Ctrl, Alt or Meta, or you could not type them.

A key that you set no longer does what it normally does in the search field, such as
pasting with Ctrl+V.

Your own modes and `stdin` have the actions `run`, `run-in-terminal` and `print`.
`theme` has `apply`, on Enter. It goes on from the layouts to the colors, and saves after
the last list. It is the only action that runs while rofinq is open.

## Custom commands

A key can run any command with the selected item:

```toml
[keys.window]
"Ctrl+K" = { exec = "kill -9 {pid}", label = "Kill" }
"Ctrl+T" = { exec = "wl-copy -- {title}", label = "Copy title" }

[keys.drun]
"Ctrl+E" = { exec = "kate {path}", label = "Edit" }

[keys.run]
"Ctrl+M" = { exec = "konsole -e man {command}", label = "Manual" }
```

The legend at the bottom of the window shows `label`, or the name of the program
without one.

| Mode | Placeholders |
|---|---|
| `window` | `{title}` `{app_id}` `{pid}` `{id}` (KWin's id for the window) |
| `drun` | `{name}` `{path}` (of the desktop file) `{id}` (its name without `.desktop`) |
| `run` | `{command}` |
| `kde` | `{name}` `{id}` (of the page, such as `kcm_nightlight`) |
| `gnome` | `{name}` `{id}` (of the page, such as `gnome-sound-panel`, or of the extension) |
| `theme` | `{kind}` (`layout` or `colors`) `{name}` `{path}` (of your own file, empty for a built-in one) |
| your own, `stdin` | `{title}` `{subtitle}` `{value}` |

Write `{{title}}` for a literal `{title}`.

### Safety

Web pages choose their window titles, so treat `{title}` as untrusted. rofinq does not
use a shell, and a value always stays a single argument. Two things are up to you:

- Put `--` before a title if the program supports it, as above. Otherwise a title that
  starts with `-` could be taken for an option.
- If you need a shell, never put a placeholder inside the script. Pass it as an
  argument: `sh -c 'echo "$1" >> ~/titles' sh {title}`

## KDE settings

`rofinq kde` lists the pages of System Settings and Info Center, with their descriptions.
It also finds them by their keywords, such as `resolution` for Display Configuration. To
have them in one list with everything else, use `rofinq window drun kde`.

rofinq reads what the installed plugins say about themselves, and does not run them. So
it also shows pages that System Settings hides, such as those for phones. They open in a
window of their own. Plugins are found in the usual folders of Qt 6, and in those in
`QT_PLUGIN_PATH`. A page without a readable plugin still shows its name, if it has a
desktop file.

## GNOME settings

`rofinq gnome` lists the pages of GNOME's Settings, and the settings of every GNOME Shell
extension that has some. It also finds them by their keywords, such as `wallpaper` for
Appearance. To have them in one list with everything else, use `rofinq window drun gnome`.

Pages inside of others, such as Night Light in Displays, are not in the list, because GNOME
does not describe them to other programs.

## Your own modes

A `[modes.<name>]` section adds a mode. Open it with `rofinq <name>`, or together with
others, such as `rofinq window drun power`. Names consist of a-z, 0-9 and `-`.

### A fixed list

```toml
[modes.power]
icon = "system-shutdown"
items = [
    { title = "Lock", exec = "loginctl lock-session", icon = "system-lock-screen" },
    { title = "Suspend", exec = "systemctl suspend" },
    { title = "Processes", exec = "htop", terminal = true },
]
```

### A list from a command

`list` is a command that prints one item per line. It runs in your home folder each
time the mode opens, and has five seconds. Here, Enter connects to a server from your SSH config:

```toml
[modes.ssh]
list = '''sed -n 's/^Host \([^*]*\)$/\1/p' .ssh/config'''
icon = "network-server"

[keys.ssh]
"Enter" = { exec = "konsole -e ssh -- {value}", label = "Connect" }
```

A line is a title, or a JSON object with the same fields as above:

```json
{"title": "Web server", "subtitle": "10.0.0.5", "value": "admin@10.0.0.5"}
```

### Reference

| Item | |
|---|---|
| `title` | The only one it needs. In `items`, `"Title"` is short for `{ title = "Title" }` |
| `subtitle`, `icon` | An icon is a name from the icon theme, or a path |
| `exec` | What Enter runs. Without it, set a command in `[keys.<name>]` |
| `terminal` | `true` runs `exec` in a terminal |
| `value` | What `{value}` stands for and `print` prints. The title if not set |

| Mode | |
|---|---|
| `items` or `list` | One of them |
| `icon` | For items without one |
| `prompt` | The text in the empty search field |
| `label` | The tag on each row in a list with several modes |

Items keep their order until you search. `exec` and `list` do not go through a shell,
so use `sh -c` for pipes and variables.

## In scripts

`rofinq stdin` shows the lines that you pipe into it, also as JSON, and prints the one
you choose. If you close it instead, the exit status is 1.

```sh
branch=$(git branch --format '%(refname:short)' | rofinq --prompt "Branch?" stdin) || exit
git switch "$branch"
```

`--prompt` works with every mode. Use `[keys.stdin]` to add keys.

## Search

- Every word has to match, in any order.
- Letters may be spread out (`ffx` finds Firefox). Descriptions and keywords of
  applications and settings have to contain the words as you type them.
- With several modes, the first one comes first, unless something else matches much
  better.
- A list shows up to 1000 items per mode. Type to find the others.
- Applications, commands and settings that you use often rank higher. A use counts half as much
  after two weeks. To start over, delete `~/.local/state/rofinq`.

## Problems

- **Errors** appear in the window. After it has closed, they are notifications.
- **From SSH or a TTY**, rofinq opens on your desktop, with the help of systemd.
- **`ROFINQ_TIMING=1 rofinq drun`** prints where the time goes: when each step ended,
  counted from the start, and how long it took. Steps that start with `frame:` repeat
  for every frame. From a shortcut, write it to a file with
  `sh -c 'ROFINQ_TIMING=1 rofinq drun 2>> ~/rofinq-timing.log'`.
- **`rofinq windows`** prints the id, application and title of every window.
