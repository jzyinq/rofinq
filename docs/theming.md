# Theming

A theme is one CSS file in `~/.config/rofinq/themes/`. It is applied on top of
[`breeze-dark.css`](../themes/breeze-dark.css), so it only contains what is different.
Themes cannot run code.

## Make a theme

1. Create `~/.config/rofinq/themes/<name>.css`:

   ```css
   :root { --accent: #ff5555; }
   window { border-radius: 16px; }
   ```

2. Run `rofinq theme preview <name> out.png` and look at the picture. It needs no
   desktop, so it also works over SSH and for coding agents. It shows three windows:
   a normal list, unusual items such as very long titles, and an error.
3. Repeat until it looks right. A mistake is an error with its line, never ignored.
4. Set `theme = "<name>"` in [`config.toml`](configuration.md). The next time rofinq
   opens, it uses the new theme. If it is broken, rofinq uses the default one and
   shows the error.

`preview` also takes a path, a mode and a scale:
`rofinq theme preview ./mine.css out.png window 2`. The mode `combi` stands for
several modes in one list.

## Elements

```
window
├── input
│   └── placeholder      while nothing is typed
├── error                only if there is a problem
├── empty                "No matches", instead of list
├── list
│   └── row              row:selected
│       ├── icon         not every item of your own modes has one
│       ├── text
│       │   ├── title
│       │   └── subtitle not every item has one
│       └── mode         "Window", "App" or "Command", only with several modes
└── legend               the keys for the selected row
    └── hint             one for each key
        ├── key
        └── label
```

## Selectors

- Elements, `*`, lists (`title, subtitle`) and descendants (`row:selected title`).
- `:selected` for the selected row.
- `window.drun`, `window.window` and `window.run` for one mode, and `window.combi` for
  several in one list:
  `window.run icon { display: none; }`. `stdin` and your own modes are classes too
- `row.window`, `row.drun` and `row.run` for one kind of row in that list:
  `row.window title { font-weight: bold; }`
- `::before` and `::after` with `content: "text"`, on `window`, `input`, `list`, `row`,
  `text`, `legend` and `hint`.

More specific rules win, then later ones, as in any CSS. So `row { background: … }`
does not change the selected row.

## Variables

Set them in `:root`, and use your own the same way: `--accent`, `--background`,
`--field` (search field), `--border`, `--text`, `--muted` (subtitles), `--error`,
`--selection` (30% accent), `--shadow`.

## Properties

Every element is a flex box, and sizes include padding and border.

| | |
|---|---|
| Size | `width` `height` `min-*` `max-*` `padding` `margin` (and each side) `gap` |
| Flex | `display: flex \| none` `flex-direction` `flex-wrap` `flex-grow` `flex-shrink` `flex-basis` `align-items` `align-self` `justify-content` `order` |
| Box | `background` (color or `linear-gradient()`) `border` (and each side) `border-width` `border-color` `border-radius` (one value) `box-shadow` (one, not inset) `opacity` |
| Text | `color` `caret-color` `font-family` `font-size` `font-weight` `font-style` `line-height` (a number) `text-align` |
| `window` only | `top` `right` `bottom` `left`: the place on the screen. Centered where not set |
| `list` only | `rows` (before it scrolls) and `columns`. These are not standard CSS |

- **Lengths:** `px`, `pt` and `%`. All scale with the display.
- **Colors:** `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`,
  `color-mix(in srgb, red 30%, transparent)`, `transparent`, `currentColor` and a few
  names.
- **Fonts:** `system-ui` is the font from your desktop's settings.

Not supported: `@` rules, nesting, `calc()`, `em`, images, animations, grid,
`position` and `:hover`.

## Examples

| | |
|---|---|
| [`breeze-light.css`](../themes/breeze-light.css) only changes variables | ![Light theme](images/breeze-light.png) |
| [`terminal.css`](../themes/terminal.css) puts each item on one line, without icons | ![Green text on black](images/terminal.png) |
| [`grid.css`](examples/grid.css) is a grid of big icons. To use it, copy it to your themes | ![Big icons in a grid](images/grid.png) |

```css
/* At the bottom of the screen */
window { top: auto; bottom: 10%; }

/* No legend */
legend { display: none; }

/* Bold titles for windows, when they share a list with applications */
row.window title { font-weight: bold; }
```
