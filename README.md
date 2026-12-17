# rofinq

A fast window switcher and application launcher for KDE Plasma, GNOME, Sway and
Hyprland, themed with CSS.

![Open windows and applications in one list](docs/images/breeze-dark.png)

- **Any key can do anything.** Enter switches to a window and Shift+Delete closes it.
  Add your own keys and commands, and a legend shows what works on the selected row.
- **One list for everything.** `rofinq window drun` finds open windows and
  applications together.
- **Your own lists.** A few lines of config make a power menu or a list of servers, and
  scripts can pipe in anything.
- **Themes are a few lines of CSS**, with a preview command that needs no desktop.
  Easy for you, and for coding agents. 19 come with rofinq, including Dracula, Catppuccin,
  Gruvbox, Nord and Tokyo Night, and `rofinq theme` switches between them.
- **Light.** One 5 MB program that opens in about 20 ms, uses about 11 MB while it is
  open, and exits when you are done. There is no background process.

It is inspired by [rofi](https://github.com/davatorium/rofi), but shares no code or
configuration with it.

## Install

You need Plasma 6, GNOME 50 as in Ubuntu 26.04, Sway or Hyprland, on Wayland.
fontconfig and libxkbcommon are usually there already.

**Download:** get the `.tar.gz` from the
[releases](https://github.com/jzyinq/rofinq/releases), unpack it, and run this in its
folder. It is built for x86_64 and needs glibc 2.39 or newer.

```
sudo install -m755 rofinq /usr/local/bin/
```

**Or build it** with Rust 1.89 or newer and `pkg-config`:

```
cargo install --locked --git https://github.com/jzyinq/rofinq
sudo install -m755 ~/.cargo/bin/rofinq /usr/local/bin/
```

Shortcuts do not look for programs in your home folder, so `/usr/local/bin` is the place
where they find it.

Then give it a key. On **GNOME**, see [its own page](docs/gnome.md). On **Plasma**, in **System Settings > Keyboard > Shortcuts**, choose
**Add New > Command or Script**, and enter a command such as
`rofinq window drun`. It can also be
[the Meta key alone](docs/configuration.md#the-meta-key). On **Sway** and **Hyprland**,
[add a line to their config](docs/configuration.md#sway-and-hyprland).

## Use

```
rofinq window        switch windows
rofinq drun          launch applications
rofinq run           run a command, with arguments if you like
rofinq window drun   several modes in one list, in this order. The default
rofinq power         your own list, from the config
ls | rofinq stdin    choose a line, and print it
rofinq theme         choose a theme, and see it at once
```

Start typing to search. Running the same command again closes rofinq, and a
different one replaces it.

| Key | |
|---|---|
| Enter | Switch to the window, launch the application or run the command |
| Shift+Enter | Launch or run it in a terminal |
| Shift+Delete | Close the window |
| Up, Down, Page Up, Page Down, Tab | Move the selection. In a grid, Left and Right too |
| Escape, or a click outside | Close rofinq |

The window switcher starts on the previous window, so Enter alone takes you back.
Applications and commands that you use often move up.

## Make it yours

```toml
# ~/.config/rofinq/config.toml
theme = "mine"

[keys.window]
"Ctrl+K" = { exec = "kill -9 {pid}", label = "Kill" }

# rofinq power
[modes.power]
items = [
    { title = "Lock", exec = "loginctl lock-session", icon = "system-lock-screen" },
    { title = "Suspend", exec = "systemctl suspend", icon = "system-suspend" },
]
```

```css
/* ~/.config/rofinq/themes/mine.css */
:root { --accent: #ff5555; }
window { border-radius: 16px; }
```

- [Configuration](docs/configuration.md): settings, keys, custom commands and your own modes
- [GNOME](docs/gnome.md): the extension for the window switcher, and shortcuts
- [Theming](docs/theming.md): how to make a theme, with a full reference
- [Contributing](CONTRIBUTING.md): how the code is organized and tested

| `ubuntu` | `cyberpunk` | `monochrome` |
|---|---|---|
| ![Orange accent and round corners](docs/images/ubuntu.png) | ![Neon colors on purple](docs/images/cyberpunk.png) | ![White text on black](docs/images/monochrome.png) |
| **`breeze-light`** | **`terminal`** | **`grid`** |
| ![Light theme](docs/images/breeze-light.png) | ![Green text on black](docs/images/terminal.png) | ![Big icons in a grid](docs/images/grid.png) |

There are also `breeze-compact`, `ubuntu-compact`, and themes in the colors of Dracula,
Catppuccin, Gruvbox, Tokyo Night, Nord, Solarized, One Dark, Kanagawa and Rosé Pine. See
[all themes](docs/theming.md#built-in-themes).

## Desktops

| | `drun`, `run`, `stdin`, your own modes | `window` |
|---|---|---|
| KDE Plasma 6 | Yes | Yes |
| [GNOME 50](docs/gnome.md), such as Ubuntu 26.04 | Yes | With an extension that rofinq installs |
| Sway 1.12, only tested automatically so far. [Tell us](https://github.com/jzyinq/rofinq/issues) how it works for you | Yes | Yes |
| Hyprland 0.57, also tested with 0.54 | Yes | Yes |
| Others on Wayland | Untested. They may work | No |

## Limits

- On Plasma, windows are listed from top to bottom, which is usually the order you used them in.
  Minimized and "keep above" windows can be out of place.
- Sway only remembers the order of windows within each workspace. Those on the current
  workspace come first.
- The search field does not support input methods, such as those for Chinese or
  Japanese.

## License

[MIT](LICENSE)
