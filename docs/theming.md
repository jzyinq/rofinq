# Theming

A look has three parts, and you can mix them freely:

- **A layout:** sizes and shapes, such as one or two lines per item.
- **Colors:** only colors, and sometimes a font, so that they work with every layout.
- **Your own theme**, if you like: any CSS on top of both.

`rofinq theme` lists the layouts, with the one in use at the top. rofinq takes on the
look of the selected one at once, so you can see each while you move through the list.
Enter chooses it, and the colors come next, in that layout. Enter there sets `layout`
and `colors` in [`config.toml`](configuration.md), keeps the rest of the file as it
is, and closes rofinq. Escape closes it without changing anything.

`rofinq theme layout` and `rofinq theme colors` list only one of them. A theme of your
own, you set in the config yourself.

```toml
layout = "compact"
colors = "nord"
```

## Layouts

| | |
|---|---|
| [`classic`](../themes/layouts/classic.css), the default: two lines per item, with icons | ![Two lines per item](images/layouts/classic.png) |
| [`compact`](../themes/layouts/compact.css): small icons and one line per item, so that more fit | ![Small rows](images/layouts/compact.png) |
| [`rounded`](../themes/layouts/rounded.css): round corners and a round search field, as in GNOME and Ubuntu | ![Round corners](images/layouts/rounded.png) |
| [`terminal`](../themes/layouts/terminal.css): one line per item, no icons, and a monospace font | ![One line per item, without icons](images/layouts/terminal.png) |

## Colors

Most are popular color schemes, so that rofinq matches your terminal and editor. Some
are made for one layout, but all work with every layout.

| | | |
|---|---|---|
| [`breeze-dark`](../themes/colors/breeze-dark.css), the default<br>![Breeze in dark colors](images/colors/breeze-dark.png) | [`breeze-light`](../themes/colors/breeze-light.css)<br>![Breeze in light colors](images/colors/breeze-light.png) | [`ubuntu`](../themes/colors/ubuntu.css), for `rounded`<br>![Orange accent](images/colors/ubuntu.png) |
| [`dracula`](../themes/colors/dracula.css)<br>![Purple and pink on dark gray](images/colors/dracula.png) | [`catppuccin-mocha`](../themes/colors/catppuccin-mocha.css), for `rounded`<br>![Pastel colors on dark blue-gray](images/colors/catppuccin-mocha.png) | [`catppuccin-latte`](../themes/colors/catppuccin-latte.css), for `rounded`<br>![Pastel colors on light gray](images/colors/catppuccin-latte.png) |
| [`gruvbox`](../themes/colors/gruvbox.css)<br>![Yellow on warm brown-gray](images/colors/gruvbox.png) | [`tokyo-night`](../themes/colors/tokyo-night.css)<br>![Blue on dark navy](images/colors/tokyo-night.png) | [`nord`](../themes/colors/nord.css)<br>![Light blue on gray](images/colors/nord.png) |
| [`solarized-dark`](../themes/colors/solarized-dark.css)<br>![Blue on dark teal](images/colors/solarized-dark.png) | [`one-dark`](../themes/colors/one-dark.css)<br>![Blue on gray](images/colors/one-dark.png) | [`kanagawa`](../themes/colors/kanagawa.css)<br>![Yellow on dark ink blue](images/colors/kanagawa.png) |
| [`rose-pine`](../themes/colors/rose-pine.css), for `rounded`<br>![Rose on dark violet](images/colors/rose-pine.png) | [`cyberpunk`](../themes/colors/cyberpunk.css)<br>![Neon colors on purple](images/colors/cyberpunk.png) | [`terminal`](../themes/colors/terminal.css), for `terminal`<br>![Green text on black](images/colors/terminal.png) |
| [`monochrome`](../themes/colors/monochrome.css), for `terminal`<br>![White text on black](images/colors/monochrome.png) | | |

## Your own

Your own layouts, colors and themes are CSS files in `~/.config/rofinq/layouts/`,
`colors/` and `themes/`. They cannot run code. Each one applies on top of the ones
before it, so it only contains what is different:

1. [`base.css`](../themes/base.css), which is the `classic` layout in `breeze-dark` colors
2. the layout
3. the colors
4. your theme

To change a built-in one, copy it into your folder under another name, and start from
there. A file with the name of a built-in one replaces it.

- **Colors** only set [variables](#variables) in `:root`. Then they work with every
  layout.
- **A layout** takes every color from the variables, and sets the rest.
- **A theme** can change anything, for whatever the other two cannot do.

### Make one

1. Create `~/.config/rofinq/colors/<name>.css`, or a layout or theme:

   ```css
   /* Red, on almost black. */
   :root { --accent: #ff5555; --background: #101010; }
   ```

   A comment at the very top describes it in `rofinq theme colors` or `layout`.

2. Run `rofinq theme preview <name> out.png` and look at the picture. It needs no
   desktop, so it also works over SSH and for coding agents. It shows three windows:
   a normal list, unusual items such as very long titles, and an error.
3. Repeat until it looks right. A mistake is an error with its line, never ignored.
4. Choose it in `rofinq theme colors`, or set `colors = "<name>"` in
   [`config.toml`](configuration.md). What is broken shows its error in
   `rofinq theme colors`, and cannot be kept. If it breaks later, rofinq leaves it out and
   shows the error.

`preview` takes names joined with `+`, such as `compact+nord`. What they do not name
is the default. A name of both a layout and colors, such as `terminal`, is both, unless
another name sets one of them. It also takes a path to a theme, a mode and a scale:
`rofinq theme preview compact+./mine.css out.png window 2`. The mode `combi` stands for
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
│       └── mode         "Window", "App", "Command", "Layout" or "Colors", only with several modes
└── legend               the keys for the selected row
    └── hint             one for each key
        ├── key
        └── label
```

## Selectors

- Elements, `*`, lists (`title, subtitle`) and descendants (`row:selected title`).
- `:selected` for the selected row.
- `window.drun`, `window.window`, `window.run`, `window.kde`, `window.gnome` and
  `window.theme` for one mode, and `window.combi` for several in one list:
  `window.run icon { display: none; }`. `stdin` and your own modes are classes too
- `row.window`, `row.drun`, `row.run`, `row.kde` and `row.gnome` for one kind of row in that list:
  `row.window title { font-weight: bold; }`
- `::before` and `::after` with `content: "text"`, on `window`, `input`, `list`, `row`,
  `text`, `legend` and `hint`.

More specific rules win, then later ones, as in any CSS. So `row { background: … }`
does not change the selected row.

## Variables

Set them in `:root`, and use your own the same way. Each has a default in
[`base.css`](../themes/base.css).

| | |
|---|---|
| `--accent` | The search field's border, and the selected row |
| `--background`, `--field` | The window, and the search field |
| `--border` | The window's border |
| `--text`, `--muted` | Titles, and subtitles and the legend |
| `--error` | Problems |
| `--selection` | The selected row, 30% accent |
| `--selected-border` | Around the selected row, `--accent` |
| `--selected-bar` | A bar of 3 px on the left of the selected row, `--selected-border` |
| `--selected-title`, `--selected-muted` | Text in the selected row, `--text` and `--muted` |
| `--key` | Keys in the legend, `--text` |
| `--shadow` | Around the window |
| `--font` | `system-ui`. Colors can choose another font, as `ubuntu` and `cyberpunk` do. The `terminal` layout always uses `monospace` |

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

The built-in [layouts](#layouts) and [colors](#colors) are examples too. Smaller ones:

```css
/* At the bottom of the screen */
window { top: auto; bottom: 10%; }

/* No legend */
legend { display: none; }

/* Bold titles for windows, when they share a list with applications */
row.window title { font-weight: bold; }
```

A grid of big icons, with the search field at the bottom. Up and Down move by a line,
and Left and Right too:

```css
window { width: 800px; }
input { order: 1; }
legend { display: none; }

list { columns: 5; rows: 3; gap: 8px; }
row { height: 110px; flex-direction: column; justify-content: center; border-width: 1px; padding: 0 8px; }
icon { width: 64px; height: 64px; }
text { flex-grow: 0; max-width: 100%; }
subtitle, mode { display: none; }
```
