# Configuration

Everything is optional. rofinq reads `~/.config/rofinq/config.toml` each time it
opens, so changes apply at once. If there is a mistake in it, rofinq uses the defaults
and shows what is wrong.

What to show is not a setting but an argument, such as `rofinq window drun`. That way
every shortcut can show something else.

## Settings

These go at the top of the file, above any `[keys…]` section.

| Setting | Default | |
|---|---|---|
| `theme` | `"breeze-dark"` | Also built in: `"breeze-light"` and `"terminal"`. Or [your own](theming.md): the name of a file in `~/.config/rofinq/themes/` without `.css`, or a path |
| `icon_theme` | Plasma's | The folder name of an icon theme |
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

Write `{{title}}` for a literal `{title}`.

### Safety

Web pages choose their window titles, so treat `{title}` as untrusted. rofinq does not
use a shell, and a value always stays a single argument. Two things are up to you:

- Put `--` before a title if the program supports it, as above. Otherwise a title that
  starts with `-` could be taken for an option.
- If you need a shell, never put a placeholder inside the script. Pass it as an
  argument: `sh -c 'echo "$1" >> ~/titles' sh {title}`

## Search

- Every word has to match, in any order.
- Letters may be spread out (`ffx` finds Firefox). Descriptions and keywords of
  applications have to contain the words as you type them.
- With several modes, the first one comes first, unless something else matches much
  better.
- Applications and commands that you use often rank higher. A use counts half as much
  after two weeks. To start over, delete `~/.local/state/rofinq`.

## Problems

- **Errors** appear in the window. After it has closed, they are notifications.
- **From SSH or a TTY**, rofinq opens on your desktop, with the help of systemd.
- **`ROFINQ_TIMING=1 rofinq drun`** prints where the time goes.
- **`rofinq windows`** prints the id, application and title of every window.
