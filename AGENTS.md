# TARS Terminal: agent work instructions

Read this top to bottom before touching anything. `PLAN.md` holds milestones,
the keep and drop crate lists, the performance budget and the decisions. This
file holds the rules.

## What we are building

A native terminal emulator for macOS, built on Zed's core: `gpui`, the
`terminal` engine, and Zed's `ui`, `theme` and `settings` crates. Nothing else.
Binary `tars`. No editor, no LSP, no AI, no collab, no project tree. macOS only;
write no `cfg` branches for Linux or Windows.

Config `~/.config/tars-terminal`, data `~/Library/Application Support/tars-terminal`,
state `~/.local/state/tars-terminal`, all from the `APP_NAME` constant.

License GPL-3.0-or-later, a derived work of Zed. Every new file carries the
GPL header. Do not relicense anything.

## Current state

- M1 to M9 done. `vendor/zed` is a sparse clone of zed at `ed8dc1b`: 61 crate
  directories. The workspace has 62 members, `apps/tars` plus the vendored
  crates; 50 of them are in the build closure.
- `apps/tars` is about 8k lines and 78 unit tests: window, shell, tabs, splits,
  settings, session, links, search, menus.
- `editor`, `project`, `workspace`, `languages`, `lsp` and `client` are not in
  the tree. The keep and drop lists are in `PLAN.md`.

## Hard rules

1. Do not edit files inside `vendor/zed`. Every exception is one line in
   `PATCHES.md`. The only source patch is `APP_NAME` in
   `crates/paths/src/paths.rs`, re-applied by `scripts/bootstrap.sh`.
2. Never add a dependency that pulls `editor`, `project`, `workspace`,
   `languages`, `lsp` or `client`. Check first:
   `cargo tree -p <crate> -e normal | grep -E 'editor|workspace|project|lsp|client'`.
   If a feature needs one, write it small and local instead.
3. `vendor/zed/crates/terminal_view` couples to the editor and is a reference
   for behavior only. Keep `vendor/zed/crates/terminal` unchanged.
4. Comment only non-obvious code. No banners, no plan references in code.
5. No emojis, no decorative characters, no em dashes. Plain English.
6. Never claim a UI works without looking at it: run the release build, take a
   screenshot, inspect it. Compiling is not proof.
7. Never invent a gpui or Zed API. Read `vendor/zed/crates`; it is the only
   truth.
8. If a gate cannot be met, stop and report. Do not fake it or cut scope
   quietly.

## Traps found the hard way

- `gpui`'s `font-kit` feature is off by default. Without it every string
  renders empty, silently. `gpui` and `gpui_platform` both need
  `features = ["font-kit"]`.
- Zed's default font families `.ZedSans` and `.ZedMono` are aliased to
  `IBM Plex Sans` and `Lilex`. Do not "fix" the names.
- Dev builds need a `.git` directory above the working directory and an
  `assets` directory next to it (a symlink to `vendor/zed/assets`). Release
  builds embed assets.
- The Metal toolchain is a separate Xcode download:
  `xcodebuild -downloadComponent MetalToolchain`.
- `cx.observe(&entity)` does not fire on events. Use `cx.subscribe` and call
  `cx.notify()` in the handler, or the window paints once and freezes.
- Actions do nothing until `cx.bind_keys` runs. No error is printed.
- Transparent title bar: `appears_transparent: true`, a traffic light position,
  and about 84 px of left padding in the first row.

## Settings scope

Terminal related only: theme, font, cursor, scrollback, bell, shell, working
directory, keymap, window options. An app-owned key goes under `terminal` in
`settings.json`; Zed's parser ignores unknown keys there. Never add editor, LSP
or AI settings. Files are `~/.config/tars-terminal/settings.json` and
`keymap.json`, loaded in `apps/tars/src/config.rs`. App code never calls the
vendored `paths` functions for them; those point at `~/.config/zed`.

## Debug hooks

Environment variables the binary reads, so a headless agent can drive and
inspect the terminal. They are the verification path for every UI gate. Keep
them.

| Variable | Effect |
| --- | --- |
| `TARS_COMMAND` | run this under `/bin/zsh -c` instead of an interactive shell |
| `TARS_SEND`, `TARS_SEND_DELAY_MS`, `TARS_ENTER` | text sent to the pty (`\n` return, `\e` escape), its delay in ms (default 2000), and an extra return 1 s later |
| `TARS_KEYS_SEQ` | comma separated keystrokes (`cmd-t`, `ctrl-tab`, `p`, `enter`), dispatched 2 s after start, 300 ms apart, first window only |
| `TARS_KEYS` | log every keystroke the app sees |
| `TARS_CLICK`, `TARS_RIGHT_CLICK`, `TARS_DRAG` | synthetic input 2.5 s after start: cmd clicks `x,y;x,y`, right clicks, drag `sx,sy>tx,ty` |
| `TARS_SELECT_ALL`, `TARS_COPY`, `TARS_PASTE` | drive clipboard actions without a keyboard |
| `TARS_TABS`, `TARS_SPLITS`, `TARS_FOCUS`, `TARS_WINDOWS` | open n tabs; splits `r` and `d`; focus `left,right,up,down`; open n windows |
| `TARS_SEARCH` | open the search bar with this query 2.5 s after start |
| `TARS_RESIZE` | shrink the window by 260x160 px, for reflow checks |
| `TARS_DUMP` | print the visible buffer as plain text with the grid size to stderr |
| `TARS_HEADLESS` | do not bring the window to the front at start |
| `TARS_WINDOW_ORIGIN` | `x,y` top-left corner of the first window, to test on a chosen screen |
| `TARS_SAVED_BOUNDS` | with `TARS_HEADLESS=1`, restore saved window bounds and display |
| `TARS_CONFIG_DIR`, `TARS_STATE_DIR` | settings and session directories instead of the user's |
| `TARS_NO_OPEN` | log a link target instead of opening it |
| `TARS_QUIT` | quit after this many seconds and print the stats report |
| `TARS_DEBUG` | extra chatter on clipboard, actions and running-indicator changes |

`TARS_SEND` fires once per terminal view, so every new tab receives it too;
raise `TARS_SEND_DELAY_MS` or test with one tab.

## Performance rules

The budget table is in `PLAN.md`. Measure in release with
`cargo run --release -p tars -- --stats`; a perf claim without those numbers is
not a claim.

- No allocation per cell per frame. Paint from `terminal.last_content`, reuse
  run buffers.
- Repaint only on terminal `Wakeup`, focus change, resize or blink. No idle
  timers. Blink only while the window is focused.
- Typing never triggers layout. One `set_size` per resize.
- No logging in the render or key path.
- A feature that would blow the budget: stop and report the trade-off.

## Build and check

Toolchain 1.100.0 is pinned. Run cargo from the repo root; nothing builds from
inside `vendor/zed`. `cargo check` takes minutes: do not kill it early.

```
cargo run --release -p tars -- --stats
cargo fmt -p tars
cargo clippy -p tars --all-targets -- -D warnings
cargo test -p tars
./scripts/bundle.sh            # release build, .app and dmg
```

## Verification gates

1. fmt, clippy and tests clean.
2. Release build starts with no panic; `--stats` is inside the `PLAN.md` budget.
3. Screenshot the window, inspect it, and confirm that what you claim is on
   screen is on screen.
4. Behavior is checked by running inside the terminal: color test, `top`,
   `vim`, `Ctrl-C`, resize, scrollback, copy and paste.
