# AGENTS.md

rofinq is a window switcher and application launcher for KDE Plasma 6, GNOME 50, Sway and
Hyprland on Wayland. It is one Rust binary, drawn on the CPU and themed with a subset of CSS.

[CONTRIBUTING.md](CONTRIBUTING.md) has a table of all files, the GNOME test setup and the
release steps. This file has what you need to change the code safely.

## Commands

```
cargo fmt
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --bins --examples && tests/e2e.sh [screenshot folder]
```

- CI runs the first three (`cargo fmt --check`), but no end-to-end tests. Run
  `tests/e2e.sh` yourself after changes to input, focus, modes, launching or startup.
- `tests/e2e.sh` uses the **release** build, including `examples/fakekey.rs`, which types
  and clicks. Without a new build, you test old code. It runs in a hidden KWin, takes
  about a minute, and needs `kwin`, `kdialog`, `spectacle` and `wl-clipboard`.
- `tests/gnome/e2e.sh` needs Docker, KVM and a virtual machine of about 10 GB. Ask before
  you create it with `tests/gnome/vm.sh create`.
- `tests/tiling/e2e.sh sway` needs Docker. `tests/tiling/e2e.sh hyprland` also needs KVM and
  a virtual machine from `VM=hyprland tests/gnome/vm.sh create`, so ask before you create it.
- **Do not open rofinq on the user's desktop to try something.** It takes the keyboard,
  and actions affect real windows. `cargo run` without arguments opens it too.
- To see how something looks, use
  `cargo run -- theme preview <layout+colors or file.css> out.png [mode] [scale]` and look at the
  picture. It needs no desktop. Write it outside the repository.

## Structure

Every start is a new process, and there is no daemon:

```
main.rs ── instance.rs   close an rofinq that is already open; stop if it showed the same
   ├─ thread: config → theme.rs/css.rs, session.rs → modes/ → windows/, desktop.rs
   ├─ thread: text.rs    fonts
   └─ overlay.rs         ask for a surface meanwhile, then run the event loop
         key   → session.press() → Outcome
         frame → session.view()  → render.rs → pixels
   close the overlay, then session.run(key) → Mode::run or a custom command → launch.rs
```

- **`overlay.rs` is the only file that knows about surfaces and input.** `session.rs`
  holds the state and knows nothing about Wayland or drawing. `render.rs` turns a `View`
  into a `Frame`, which is why `theme preview` works without a desktop.
- **A `Mode`** (`modes/mod.rs`) is a source of items and the actions on them. `stdin` and
  modes from the config are both `modes/custom.rs`.
- **`windows/`** picks a backend by `XDG_CURRENT_DESKTOP`, or by `SWAYSOCK` and
  `HYPRLAND_INSTANCE_SIGNATURE`: `kwin.rs` speaks a private KWin protocol, `gnome.rs` calls
  our GNOME Shell extension through `busctl`, `sway.rs` and `hyprland.rs` use their sockets.
- `themes/**/*.css` and `gnome-extension/*` are compiled into the binary.

## Design choices

Keep these unless the user asks for something else.

- **Opening is fast, about 20 ms.** `ROFINQ_TIMING=1` prints the steps. Never read all
  installed fonts or icons: fontconfig picks single files, and only visible icons are
  loaded. Starting a process takes milliseconds, so avoid it before the first frame.
- **No toolkit, no GPU, few dependencies.** This keeps the binary near 5 MB and memory
  near 11 MB. The drawing and text crates have default features turned off. Ask before
  adding a dependency.
- **Mistakes never lock the user out.** With a broken config, theme or mode, rofinq still
  opens with whatever works and shows the error. Only if no mode works does it fail, with
  a notification, because nobody sees stderr after a shortcut.
- **Mistakes are never ignored either.** Unknown config fields, actions, placeholders and
  CSS properties are errors that say where they are and what is allowed.
- **Titles and other item values are untrusted.** Web pages choose window titles. Commands
  are split into arguments first, and placeholders are filled in afterwards, once. Never
  build a shell command from them, and never split or scan the result again.
- **The overlay closes before the action runs.** Otherwise the new window may not get the
  focus.
- **Programs start through `systemd-run`**, in a unit of their own, so that they outlive
  whatever started rofinq. Without systemd, they start directly. Always use `Launch`.
- **Arguments say what to show, the config says how it looks and behaves.** Do not add
  command line options for appearance or keys.
- **Scores are comparable between modes**, because `rofinq window drun` ranks both in one
  list. Use `Matcher`, and keep bonuses small. `ORDER_BONUS` in `session.rs` favors
  earlier modes.
- **A look is layers:** `themes/base.css`, then a layout from `themes/layouts/`, then
  colors from `themes/colors/`, then the user's own theme. A change in `base.css` affects
  every look, including those of users. Colors only set variables in `:root`, and
  layouts take every color from variables, so that each works with all of the others.

## Easy to get wrong

- `key_name` in `overlay.rs` and `normalize_key` in `config.rs` must name keys the same
  way, such as `Ctrl+Shift+X`.
- Layout and drawing use physical pixels, Wayland surfaces use logical ones. Test with
  `SCALE=1.5 tests/e2e.sh`.
- GNOME has no layer-shell, so rofinq is a transparent maximized window there, and closes
  when it loses the focus. `Cover` in `overlay.rs` has both variants.
- `kwin.rs` binds at most version 16 of the window protocol on purpose. Version 17 sends
  the stacking order differently.
- Hyprland changed the language of its socket to Lua between 0.54 and 0.57. `hyprland.rs`
  tries both, but the test only covers the new one.
- The D-Bus interface is in both `gnome-extension/extension.js` and `windows/gnome.rs`.
  Users only get a new extension when they run `install-gnome-extension` and log in again,
  so the binary can meet an older one.
- stdout belongs to the answer of `rofinq stdin`, which scripts read. If nothing is
  chosen, the exit code is 1. Diagnostics go to stderr.
- A new subcommand has to be added to `RESERVED` in `config.rs`, so that no custom mode
  takes its name.

## When you add something

- **A mode:** implement `Mode`, add it to `NAMES` and `create` in `modes/mod.rs`, and give
  it sample items in `theme.rs`. Document it in `README.md`, `docs/configuration.md`,
  `docs/theming.md` and `USAGE` in `main.rs`.
- **A CSS property:** add it to `set` in `css.rs`, and to `docs/theming.md`.
- **A CSS element:** add it to `ELEMENTS` in `css.rs`, build it in `render.rs`, style it in
  `themes/base.css`, and add it to the tree in `docs/theming.md`.
- **A setting:** add it to `Config` in `config.rs`, and to `docs/configuration.md`.
- **A change to how things look:** after a release build, run `docs/images.sh` to update
  the pictures. It needs `ffmpeg`.

Parsing and ranking have unit tests at the end of their file. What the user sees and does
is tested with a `check` in `tests/e2e.sh`. Its keys are Linux key codes, so add a comment
with what they type.

## Style

- Errors are `anyhow`, with context that helps the user: what is wrong, where, and what to
  do instead. Do not panic on anything that comes from outside.
- Comments are short and say why, not what. `unsafe` needs a `SAFETY` comment.
- Documentation and messages use plain, short sentences and no jargon. `README.md` stays
  short, and details go to `docs/`.
- Commit subjects are short and imperative, such as `Support GNOME`, without prefixes like
  `feat:`.
