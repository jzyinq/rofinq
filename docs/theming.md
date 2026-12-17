# Theming

`rofinq theme` lists the built-in themes and your own, with the one in use at the top.
Enter applies the selected one at once, and rofinq stays open, so you can try the next
one. It sets `theme` in [`config.toml`](configuration.md), and keeps the rest of the
file as it is. Escape closes it.

## Built-in themes

| | |
|---|---|
| `breeze-dark`, the default. Every other theme starts from [this one](../themes/breeze-dark.css) | ![Breeze in dark colors](images/breeze-dark.png) |
| [`breeze-light`](../themes/breeze-light.css) only changes variables | ![Light theme](images/breeze-light.png) |
| [`breeze-compact`](../themes/breeze-compact.css) has small icons and one line per item | ![Small rows](images/breeze-compact.png) |
| [`ubuntu`](../themes/ubuntu.css) looks like Ubuntu 26.04, with the Ubuntu Sans font if you have it | ![Orange accent and round corners](images/ubuntu.png) |
| [`ubuntu-compact`](../themes/ubuntu-compact.css) is `ubuntu` with small icons and one line per item | ![Small orange rows](images/ubuntu-compact.png) |
| [`cyberpunk`](../themes/cyberpunk.css) glows in neon colors | ![Neon colors on purple](images/cyberpunk.png) |
| [`terminal`](../themes/terminal.css) puts each item on one line, without icons | ![Green text on black](images/terminal.png) |
| [`monochrome`](../themes/monochrome.css) is black and white, like a plain terminal | ![White text on black](images/monochrome.png) |
| [`grid`](../themes/grid.css) is a grid of big icons | ![Big icons in a grid](images/grid.png) |

These use the colors of popular color schemes, so that rofinq matches your terminal and
editor:

| | |
|---|---|
| [`dracula`](../themes/dracula.css), Dracula: purple and pink on dark gray | ![Purple and pink on dark gray](images/dracula.png) |
| [`catppuccin-mocha`](../themes/catppuccin-mocha.css), Catppuccin Mocha: soft pastels on dark blue-gray | ![Pastel colors on dark blue-gray](images/catppuccin-mocha.png) |
| [`catppuccin-latte`](../themes/catppuccin-latte.css), Catppuccin Latte: the light flavor of Catppuccin | ![Pastel colors on light gray](images/catppuccin-latte.png) |
| [`gruvbox`](../themes/gruvbox.css), Gruvbox: warm retro yellow, with square corners | ![Yellow on warm brown-gray](images/gruvbox.png) |
| [`tokyo-night`](../themes/tokyo-night.css), Tokyo Night: blue and violet on a dark night sky | ![Blue on dark navy](images/tokyo-night.png) |
| [`nord`](../themes/nord.css), Nord: frosty blue on arctic gray | ![Light blue on gray](images/nord.png) |
| [`solarized-dark`](../themes/solarized-dark.css), Solarized Dark: calm blue on deep teal | ![Blue on dark teal](images/solarized-dark.png) |
| [`one-dark`](../themes/one-dark.css), One Dark: Atom's blue accent on cool gray | ![Blue on gray](images/one-dark.png) |
| [`kanagawa`](../themes/kanagawa.css), Kanagawa: muted ink colors from Hokusai's The Great Wave | ![Yellow on dark ink blue](images/kanagawa.png) |
| [`rose-pine`](../themes/rose-pine.css), Rosé Pine: soft rose and iris on deep violet | ![Rose on dark violet](images/rose-pine.png) |

To change one, copy it to your themes folder under another name, and start from there.

## Your own

A theme is one CSS file in `~/.config/rofinq/themes/`. It is applied on top of
[`breeze-dark.css`](../themes/breeze-dark.css), so it only contains what is different.
Themes cannot run code.

### Make a theme

1. Create `~/.config/rofinq/themes/<name>.css`:

   ```css
   /* Red, with round corners. */
   :root { --accent: #ff5555; }
   window { border-radius: 16px; }
   ```

   A comment at the very top describes the theme in `rofinq theme`.

2. Run `rofinq theme preview <name> out.png` and look at the picture. It needs no
   desktop, so it also works over SSH and for coding agents. It shows three windows:
   a normal list, unusual items such as very long titles, and an error.
3. Repeat until it looks right. A mistake is an error with its line, never ignored.
4. Choose it in `rofinq theme`, or set `theme = "<name>"` in
   [`config.toml`](configuration.md). A broken theme shows its error in
   `rofinq theme`, and is not applied. If it breaks later, rofinq uses the default
   one and shows the error.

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
│       └── mode         "Window", "App", "Command" or "Theme", only with several modes
└── legend               the keys for the selected row
    └── hint             one for each key
        ├── key
        └── label
```

## Selectors

- Elements, `*`, lists (`title, subtitle`) and descendants (`row:selected title`).
- `:selected` for the selected row.
- `window.drun`, `window.window`, `window.run` and `window.themes` for one mode, and `window.combi` for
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

The [built-in themes](#built-in-themes) are examples too. Smaller ones:

```css
/* At the bottom of the screen */
window { top: auto; bottom: 10%; }

/* No legend */
legend { display: none; }

/* Bold titles for windows, when they share a list with applications */
row.window title { font-weight: bold; }
```
