# Contributing

## Build and test

```
cargo test
cargo build --release --bins --examples && tests/e2e.sh
```

`tests/e2e.sh` opens rofinq in a hidden KWin, types and clicks, and checks what
happens. It has its own D-Bus and home directory, so it never touches your desktop. It
needs `kwin`, `kdialog`, `spectacle` and `wl-clipboard`, and takes about a minute.

- `tests/e2e.sh <folder>` also saves screenshots.
- `SCALE=1.5 tests/e2e.sh` tests a scaled screen.

### GNOME

`tests/gnome/e2e.sh` does the same in a real Ubuntu desktop, in a virtual machine. It
needs Docker and KVM, and nothing else on your system. Create the machine once with
`tests/gnome/vm.sh create`. It takes a few minutes and several GB in
`~/.cache/rofinq-vm`.

To watch the test, start the machine yourself and open the address it prints:

```
tests/gnome/vm.sh start
tests/gnome/vm.sh view
KEEP=1 tests/gnome/e2e.sh
tests/gnome/vm.sh stop
```

### Sway and Hyprland

`tests/tiling/e2e.sh sway` runs Sway in a container, without a screen. It only needs Docker.

Hyprland needs a graphics card, so `tests/tiling/e2e.sh hyprland` uses a virtual machine,
like GNOME. Create it once with `VM=hyprland tests/gnome/vm.sh create`. It is in
`~/.cache/rofinq-hyprland-vm`. `VM=hyprland` works with the other commands of `vm.sh` too.

Before a commit, run `cargo fmt` and `cargo clippy --all-targets`. After a change to
how things look, run `docs/images.sh` to update the pictures.

## How it works

Every start is a new process:

1. `instance.rs` checks whether rofinq is already open, and closes that one. If it
   showed the same, that is all.
2. `main.rs` reads items and fonts in threads, while `overlay.rs` asks the compositor
   for a surface.
3. `overlay.rs` handles input until the user is done. `session.rs` decides what a key
   does, and `render.rs` draws each frame on the CPU.
4. The window closes first. Then the action runs, so that the new window gets focus.

| File | |
|---|---|
| `main.rs` | Command line and startup |
| `instance.rs` | Only one open window at a time |
| `overlay.rs` | Wayland: surfaces, keyboard, mouse, clipboard |
| `session.rs` | Search text, selection, and what keys do |
| `modes/` | `window`, `drun`, `run`, `theme`, `pages` for `kde` and `gnome`, and `custom` for `stdin` and modes from the config |
| `windows/` | Lists, focuses and closes windows, through KWin, our GNOME extension, Sway or Hyprland |
| `../gnome-extension/` | That extension. It is part of the program |
| `desktop.rs`, `launch.rs` | Reads desktop files, starts programs |
| `kcm.rs` | Reads what KDE's settings plugins say about themselves, for `kde` |
| `gnome_pages.rs` | Finds GNOME's settings and those of extensions, for `gnome` |
| `matcher.rs`, `history.rs` | Search ranking, and how often things are used |
| `config.rs`, `template.rs` | `config.toml`, and placeholders in commands |
| `css.rs`, `theme.rs` | The CSS subset, finding layouts, colors and themes, `theme preview` |
| `render.rs`, `text.rs`, `icons.rs` | Layout and drawing, fonts, icon themes |
| `settings.rs` | The font and icons of the desktop |
| `../packaging/` | What is in the `.deb` and `.rpm` packages |
| `site/` | The website, rof.inq.pm: plain HTML without a build step. `docs/images.sh` draws its pictures |

## Rules

- **Opening has to stay fast.** Check with `ROFINQ_TIMING=1`. Never read all installed
  fonts or icons.
- **Mistakes never lock the user out.** A broken config, layout, colors or theme falls back to the
  default and shows the error.
- **Window titles are untrusted.** They must never reach a shell or be split into
  several arguments.
- **Arguments say what to show, the config says how it looks and behaves.**

## Add things

- **A mode:** implement `Mode` in `modes/`, and add it to `NAMES` and `create` in
  `modes/mod.rs`. Give it sample items in `theme.rs`, and document it.
- **A CSS property:** add it to `set` in `css.rs`, and to `docs/theming.md`.

## Release

1. Set the new `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, and
   commit both.
2. Tag that commit with the same version, and push both:

   ```
   git tag v1.2.3
   git push origin main v1.2.3
   ```

GitHub then builds rofinq and publishes a release with a `.deb`, a `.rpm` and a `.tar.gz`.
`packaging/nfpm.yaml` says what is in the packages. A tag such as
`v1.2.3-beta.1` becomes a pre-release. To try the build without a release, start the
Release workflow by hand on the Actions page.
