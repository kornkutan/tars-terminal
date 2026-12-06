<p align="center">
  <img src="apps/tars/resources/icon.png" width="128" height="128" alt="TARS Terminal app icon">
</p>

<h1 align="center">TARS Terminal</h1>

<p align="center">
  A fast, lightweight native terminal emulator for macOS, written in Rust on
  Zed's <code>gpui</code>. No editor inside. The base for a terminal built for
  agentic workflows.
</p>

<p align="center">
  <img src="docs/screenshots/main.png" width="880" alt="TARS Terminal window with styled text, the 16 color palette, truecolor and a clickable link">
</p>

<p align="center">
  <a href="https://github.com/kornkutan/tars-terminal/releases/latest">Download the dmg</a>
  &nbsp;|&nbsp;
  <a href="docs/screenshots/splits.png">Splits</a>
  &nbsp;|&nbsp;
  <a href="docs/screenshots/search.png">Search</a>
</p>

## Why

Zed paints a terminal very well: GPU text, a glyph atlas, a frame only when the
terminal wakes up. None of that needs an editor. TARS Terminal keeps those
parts and drops the rest: 61 crates instead of 255, a 26 MB binary, no editor.

## Where it is going

This is the first step toward a terminal for agentic workflows: a place to run
and watch coding agents on a terminal that stays out of the way. None of that
is built yet. What is here is the terminal it will be built on.

## Features

- Tabs and splits, drag to reorder, `cmd-1` to `cmd-9` to select
- Search in scrollback, clickable URLs and file paths
- A bar on a pane while a command runs, can be turned off
- Session restore for every window
- Themes, font size and key bindings from JSON, light and dark mode
- System bell, IME, menus

## Performance

Release build on an M3 Pro, printed by `tars --stats`.

| Metric | Result |
| --- | --- |
| Cold start to first frame | 145 to 180 ms |
| Key to shell echo, idle | p95 1.0 ms |
| CPU per frame, 4 panes under `yes` | p95 4.5 ms |
| Memory, 4 panes with full scrollbacks | 162 MB |

## Install

Download the dmg from [Releases](https://github.com/kornkutan/tars-terminal/releases/latest)
and drag the app to Applications. The app is signed ad-hoc, so open it with a
right click the first time.

Build from source (Xcode with the Metal toolchain):

```sh
./scripts/bootstrap.sh          # fetch vendor/zed at the pinned commit
cargo run --release -p tars
./scripts/bundle.sh             # .app and dmg in target/release/bundle
```

## Keys

- Tabs: `cmd-t` new, `cmd-w` close, `cmd-1` to `cmd-9` select
- Panes: `cmd-d` split right, `cmd-shift-d` split down, `cmd-alt` with an arrow moves focus
- Terminal: `cmd-c`, `cmd-v`, `cmd-a` select all, `cmd-k` clear
- Search: `cmd-f`, `enter` next, `escape` close
- Links: `cmd-click`
- Font: `cmd-=` bigger, `cmd--` smaller, `cmd-0` reset
- Window: `cmd-n` new, `cmd-q` quit

## Settings

`~/.config/tars-terminal/settings.json` and `keymap.json`, written on first run.

```json
{
  "theme": "One Dark",
  "terminal": {
    "font_size": 13,
    "cursor_shape": "bar",
    "bell": "system",
    "running_indicator": true
  }
}
```

## Docs

- `PLAN.md`: milestones, performance budget, measured numbers, decisions
- `AGENTS.md`: rules for working in this code base, and traps already paid for
- `PATCHES.md`: the one line changed inside `vendor/zed`

## License

GPL-3.0-or-later. Derived from [Zed](https://github.com/zed-industries/zed).
