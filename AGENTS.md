# TARS Terminal: agent work instructions

Read this file top to bottom before touching anything. Then read `PLAN.md`.
The plan holds the milestones and the keep/drop crate list. This file holds the
rules you must not break.

## What we are building

A native terminal emulator for macOS, built on Zed's core: the `gpui` UI
framework, the `terminal` engine (alacritty fork plus Zed's terminal model),
Zed's `ui`, `theme` and `settings` crates, and nothing else.

macOS only. Linux and Windows are out of scope until the macOS build ships. Do
not write `cfg` branches for them and do not test them.

Product name: TARS Terminal. Binary: `tars`. No text editor. No LSP. No AI. No
collab. No project tree. A terminal, tabs, splits, a title bar and settings.

Config is `~/.config/tars-terminal`, data is
`~/Library/Application Support/tars-terminal`, state is
`~/.local/state/tars-terminal`. All three come from the `APP_NAME` constant.

Runtime performance is a requirement with a budget in `PLAN.md`. Input latency
and frame time are acceptance gates, same as correctness.

License: GPL-3.0-or-later. It is a derived work of Zed (`crates/terminal`,
`crates/ui`, `crates/theme` are GPL-3.0-or-later; `gpui` is Apache-2.0).
Every new file carries the GPL header. Do not relicense anything.

## Current state (as of 2026-12-06)

- `vendor/zed` is a sparse clone of zed-industries/zed at `ed8dc1b`, cut down
  to what the build needs: 61 crate directories, 400k lines of Rust, 58 MB on
  disk. `scripts/bootstrap.sh` holds the list and rebuilds the tree.
- The cargo workspace has 62 members: `apps/tars` plus 61 vendored crates. The
  build closure of `tars` is 50 of them; the rest are there for other targets,
  dev builds or the lock file. `editor`, `project`, `workspace`, `languages`,
  `lsp` and `client` are not in the tree any more.
- `apps/tars` is 6.7k lines: window, live shell, scrollbar, tabs, splits,
  settings, session restore, links, search. 37 unit tests. Milestone status and
  the measured performance numbers are in `PLAN.md`.
- `.context/PRIME.md` carries the hand-off notes between sessions.

## Hard rules

1. Do not edit files inside `vendor/zed`. Every exception goes in `PATCHES.md`
   as one line: crate, file, what changed, why. Right now there is exactly one
   source patch, `APP_NAME` in `crates/paths/src/paths.rs`, and it is re-applied
   by `scripts/bootstrap.sh` after every checkout.
2. Do not add a dependency that pulls `editor`, `project`, `workspace`,
   `languages`, `lsp` or `client`. That is the whole point of this fork. Check
   before you type:
   `cargo tree -p <crate> -e normal | grep -E 'editor|workspace|project|lsp|client'`
   If a feature needs one of those, write it small and local instead.
3. Do not fork `terminal_view` wholesale. It has 103 crates in its closure.
   Copy the rendering algorithm, drop the editor coupling, write the glue
   yourself. See "Rewrite, do not port" below.
4. Do not write a comment unless the code is non-obvious. No section banners,
   no restating the function name, no plan references in code.
5. No emojis, no decorative characters, no em dashes. Plain English in docs
   and in the response to The Principal.
6. Never claim a UI works without looking at it. `cargo run -p tars`, then a
   screenshot, then `vision` on the screenshot. Rust compiling is not proof.
7. Never invent a gpui or Zed API. Read the source in `vendor/zed/crates` or
   run `codegraph_search` / `read`. The API moves fast; the vendored tree is
   the only truth.
8. If a milestone gate cannot be met, stop and report. Do not fake it, do not
   mark it done, do not silently reduce scope.

## Traps found the hard way

- `gpui`'s `font-kit` feature is off by default. Without
  `gpui = { workspace = true, features = ["font-kit"] }` and the same on
  `gpui_platform`, the text system reports zero fonts and every string renders
  empty, silently. Check `cx.text_system().all_font_names()` when text
  disappears.
- Zed's default fonts are the private family names `.ZedSans` and `.ZedMono`.
  gpui maps them to `IBM Plex Sans` and `Lilex`, both bundled in
  `assets/fonts`, so the app takes Zed's defaults and sets no font override.
  Do not "fix" the family names; the aliasing is what Zed ships.
- Dev builds read assets from disk at runtime and need a `.git` directory above
  the working directory plus an `assets` directory next to it. That is why the
  repo is a git repo and why `assets` is a symlink to `vendor/zed/assets`.
  Release builds embed assets and do not care.
- The Metal toolchain is a separate Xcode 26 download. Without it the
  `gpui_apple` build fails. Installed on this machine with
  `xcodebuild -downloadComponent MetalToolchain`.
- macOS title bar: `appears_transparent: true` plus a traffic light position,
  then leave about 84 px of left padding in the first row of the window.

## Rewrite, do not port

`vendor/zed/crates/terminal_view` is 11.9k lines and couples to editor, project
and workspace. Use it as a reference for behavior only. Split it like this:

| Upstream file | Lines | What we do |
|---|---|---|
| `terminal_element.rs` | 3127 | Port the cell layout and paint loop. Replace `editor::CursorLayout` and `editor::HighlightedRange` with local structs. Drop `BlockProperties` blocks, drop `Workspace` from hover. |
| `terminal_view.rs` | 3771 | Write fresh at ~1500 lines: focus, key dispatch, mouse selection, IME, paste, links, scroll. Drop search, inline assist, tasks, debugger, rename editor, `Item` trait. |
| `terminal_panel.rs` | 3446 | Replace with a 400 line tab strip plus a recursive split node. No dock, no panel buttons, no project search. |
| `persistence.rs` | 543 | Replace with a JSON session file. No `db`, no sqlez. |
| `terminal_path_like_target.rs` | 1013 | Keep the hover and click-to-open behavior, minus `project::open_local_paths`. |
| `terminal_scrollbar.rs` | 87 | Keep as is, it is already small. |

Keep `vendor/zed/crates/terminal` unchanged. It is the VT engine, 11.2k lines,
GPL, no editor dependency.

## Settings scope

Settings are terminal related only: theme, terminal font and size, cursor shape
and blink, scrollback, bell, shell and working directory, keymap, window
options. No editor keys, no LSP keys, no AI keys, no project keys. If a feature
needs a setting, add it to the terminal settings shape, not to Zed's editor
settings. The files are `~/.config/tars-terminal/settings.json` and `keymap.json`,
loaded in `apps/tars/src/config.rs`. App code never calls the vendored `paths`
functions for them: they point at `~/.config/zed`.


## Debug hooks

The binary reads these environment variables. They exist so a headless agent can
drive and inspect the terminal without a human at the keyboard. Keep them, they
are the verification path for every UI gate.

| Variable | Effect |
| --- | --- |
| `TARS_COMMAND` | run this command under `/bin/zsh -c` instead of an interactive shell |
| `TARS_SEND` | send this text to the pty 2 s after start, `\n` for return, `\e` for escape |
| `TARS_SEND_DELAY_MS` | delay in ms before `TARS_SEND` is sent, default 2000 |
| `TARS_ENTER` | send a return 1 s after the other injected input |
| `TARS_RESIZE` | shrink the window by 260x160 px, for reflow checks |
| `TARS_SELECT_ALL`, `TARS_COPY`, `TARS_PASTE` | drive clipboard actions without a keyboard |
| `TARS_DUMP` | print the visible buffer as plain text, with grid size, to stderr |
| `TARS_WINDOW_ORIGIN` | `x,y` top-left corner of the first window in global screen points, for testing on a chosen screen |
| `TARS_TABS` | open this many tabs 2 s after start, for tab strip checks |
| `TARS_SPLITS` | `r` and `d` per split (right, down), applied to the focused pane 2 s after start |
| `TARS_FOCUS` | `left,right,up,down` comma separated, focus moves 3 s after start |
| `TARS_KEYS_SEQ` | comma separated keystrokes (`cmd-t`, `ctrl-tab`, `p`, `enter`), dispatched through the keymap 2 s after start, 300 ms apart |
| `TARS_STATE_DIR` | session file directory instead of `~/.local/state/tars-terminal` |
| `TARS_CONFIG_DIR` | read and write settings and keymap from this directory instead of `~/.config/tars-terminal` |
| `TARS_HEADLESS` | when set, the app does not bring its window to the front at start, for tests that must not steal focus |
| `TARS_QUIT` | quit after this many seconds and print the stats report, for headless perf runs |
| `TARS_CLICK` | `x,y;x,y` window points, synthetic cmd clicks 2.5 s after start, 600 ms apart |
| `TARS_RIGHT_CLICK` | same format, synthetic right clicks that open the context menu |
| `TARS_DRAG` | `sx,sy>tx,ty` window points, synthetic mouse drag 2.5 s after start, for tab drag reorder |
| `TARS_WINDOWS` | open this many windows 2 s after start, for session tests |
| `TARS_SAVED_BOUNDS` | with `TARS_HEADLESS=1`, restore saved window bounds and display instead of the headless placement |
| `TARS_NO_OPEN` | log the link target instead of opening it, so tests never launch a browser or Finder |
| `TARS_SEARCH` | open the search bar with this query 2.5 s after start |
| `TARS_DEBUG` | extra chatter on the clipboard and action paths, prints running-indicator state changes |
| `TARS_KEYS` | log every keystroke seen by the app |

`TARS_SEND` fires once per terminal view, so in a multi-tab test every new tab
also receives it; raise `TARS_SEND_DELAY_MS` or test with one tab.

Keyboard and mouse tests from the shell use `osascript` with System Events, which
is allowed on this machine: `set frontmost to true`, then `keystroke "v" using
command down`.

## Two gotchas that cost hours

1. `cx.observe(&entity)` does not fire when the entity emits an `Event`. Use
   `cx.subscribe(&entity, handler)` and call `cx.notify()` in the handler, or the
   window paints one frame and then never updates again.
2. A widget's actions do nothing until `cx.bind_keys` actually runs. A missing
   call looks exactly like a broken keymap: keystrokes reach the view, the
   handlers never fire, and no error is printed anywhere.

## Performance rules

The budget table is in `PLAN.md`. These are the rules that keep us inside it.

- No allocation per cell per frame. Paint from `terminal.last_content`, reuse
  run buffers.
- Repaint only on terminal `Wakeup`, focus change, resize or blink. No timers
  that wake the app for nothing.
- Blink timer only while the window is focused.
- Typing must not trigger layout. Only bounds and font changes do.
- One `set_size` per resize, applied once per frame.
- No logging in the render or key path.
- Measure in release. `cargo run --release -p tars -- --stats` prints boot
  phases, frame times and input latency. A perf claim without those numbers is
  not a claim.
- If a feature would blow the budget, report the trade-off to The Principal
  instead of shipping it and hoping.

## Layout

```
Cargo.toml           workspace root: members, zed workspace.dependencies, profiles
Cargo.lock           one lock for everything
rust-toolchain.toml  1.100.0
assets -> vendor/zed/assets    symlink, dev builds read assets from the repo root
AGENTS.md            this file
PLAN.md              milestones, keep/drop list, risks
PATCHES.md           every edit inside vendor/zed
scripts/bootstrap.sh rebuilds vendor/zed
scripts/bundle.sh    .app and dmg into target/release/bundle
scripts/make-icon.py draws the icon and builds AppIcon.icns (needs Pillow and numpy)
vendor/zed/          upstream source, sparse checkout, no Cargo.toml (kept as Cargo.toml.upstream)
apps/tars/           the product crate
  src/main.rs        boot: platform, assets, settings, theme, fonts, window
  src/app.rs         root view: title bar, tab strip, split tree
  src/terminal/      view, element, blink, scrollbar, links
  src/pane.rs        tabs and splits
  src/config.rs      settings and keymap paths; change_setting rewrites settings.json
  src/menu.rs        menu bar, About window, font size and theme actions
  src/session.rs     JSON session restore
  resources/         AppIcon.icns and the 1024 px master, built by scripts/make-icon.py
```

The workspace lives at the repo root, not inside `vendor/zed`, because cargo
crates that use `workspace = true` inheritance must be members of the workspace
that owns them, and a member cannot sit outside the workspace directory. Zed's
`Cargo.toml` is kept as `vendor/zed/Cargo.toml.upstream` so workspace tables can
be copied from it.

## Build and check

Toolchain 1.100.0 comes from `vendor/zed/rust-toolchain.toml` and is already
installed. Run cargo from inside the workspace that owns the manifest.

```
cargo check -p terminal      # base sanity, keep it green
cargo run -p tars            # the product, dev profile
cargo run --release -p tars -- --stats
cargo fmt -p tars
cargo clippy -p tars --all-targets -- -D warnings
cargo test -p tars
./scripts/bundle.sh            # release build, .app and dmg
```

Run cargo from the repo root. Nothing builds from inside `vendor/zed`.

`cargo check` on this machine takes minutes because Zed's dependency graph is
large. Do not kill it early and do not assume a timeout is a failure.

## Verification gates per milestone

1. `cargo check -p tars` clean.
2. `cargo run --release -p tars` starts, no panic in stderr. The `--stats`
   numbers are inside the `PLAN.md` budget.
3. Screenshot with `screencapture -x /tmp/tars.png`, then `vision` on it.
   Confirm the thing you claim is on screen is on screen.
4. Terminal behavior is checked by running inside it: `printf` color test,
   `ls --color`, `top`, `vim`, `Ctrl-C`, resize, scrollback, copy and paste.

## Definition of no editor

Dropped, and staying dropped: `editor`, `multi_buffer`, `buffer_diff`,
`text`/`rope` as editing surfaces, `language`, `languages`, `grammars`, `lsp`,
`project`, `worktree`, `search`, `file_finder`, `project_panel`, `outline*`,
`git*`, `dap`, `debugger*`, `collab*`, `client`, `rpc`, `remote*`, `agent*`,
`copilot*`, `repl`, `vim`, `tasks_ui`, `extensions*`, `theme_extension`,
`auto_update*`, `sqlez`, `snippet*`, `markdown*`, `docs_preprocessor`,
`node_runtime`.

Still linked, not used: `git`, `rope`, `text`, `telemetry`, `telemetry_events`,
`proto`, `net`, `cloud_llm_client`, `language_model_core` come in through `fs`
and `settings_content` under `settings`. Nothing starts telemetry at runtime.
Cutting them means patching `fs`; the decision is open in `PLAN.md`.

Not because they are bad. Because they are editor product and we are not an
editor. `PLAN.md` has the full keep list.

## Working with The Principal

Address him as The Principal. Report in his format: answer first, then facts as
bullets with the tool and target that produced them. Long work ends with a
delta, not a re-summary. If you disagree with a spec, say so before building it.

Commit messages are one line: `type: subject`, lowercase, imperative, under 72
characters, plain `git commit -m`. No body.
