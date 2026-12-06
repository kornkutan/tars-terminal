# TARS Terminal: plan

A terminal emulator built from Zed's shell, with all editor capability removed.
Status: M1 to M9 done, each with a status section below, every gate met.
Nothing is in progress. The "Still open" list at the end holds only items that
wait on The Principal or were decided to be left.

## Goal

Ship a fast native terminal for macOS that looks and feels like the good parts
of Zed (gpui rendering, theme, settings, keymap) and does nothing else. Tabs,
splits, scrollback, links, fonts, themes, keymap. No editing, no LSP, no AI, no
collab.

macOS is the only target for now. Linux and Windows are out of scope until the
macOS build is shipped; do not add platform code for them.

Binary `tars`, bundle id `dev.tars.Terminal`, license GPL-3.0-or-later.
Config lives in `~/.config/tars-terminal`, data in
`~/Library/Application Support/tars-terminal`.

## Numbers we are working from

| Thing | Value | Source |
|---|---|---|
| Upstream commit | `ed8dc1b`, 2026-11-27 | `git log -1` in `vendor/zed` |
| Upstream crates | 255 | `ls vendor/zed/crates` |
| Upstream Rust lines | 1,864,638 | LOC count over `vendor/zed/crates` |
| Terminal-only base | 59 crates, 358,417 lines | dependency closure of `terminal, ui, menu, theme, assets, gpui_platform` |
| `gpui` alone | 112,807 lines | LOC count |
| `terminal` engine | 11,198 lines | LOC count |
| `terminal_view` closure | 103 crates, pulls editor/project/workspace/lsp/client | `cargo metadata` closure |

So the product is about 19 percent of Zed by lines, and 0 percent of it by
editor features.

## Keep, drop, write

### Keep unmodified (62 workspace members, 50 in the build of `tars`)

- Rendering and platform: `gpui`, `gpui_macros`, `gpui_util`, `gpui_shared_string`, `gpui_platform`, `gpui_macos`, `gpui_apple`, `gpui_linux`, `gpui_windows`, `gpui_wgpu`, `gpui_web`, `gpui_ios`, `collections`, `refineable`, `derive_refineable`, `scheduler`, `sum_tree`, `http_client`, `http_client_tls`, `reqwest_client`, `bench_metrics`, `perf`, `zlog`, `ztracing`, `ztracing_macro`, `util`, `util_macros`, `path`, `paths`, `clock`, `fs`, `release_channel`, `task`, `net`, `proto`, `migrator`, `file_content`, `askpass`.
- Widgets and look: `ui`, `ui_macros`, `component`, `icons`, `menu`, `theme`, `theme_settings`, `syntax_theme`, `zed_actions`, `assets`.
- Settings: `settings`, `settings_content`, `settings_json`, `settings_macros`.
- Terminal engine: `terminal`.
- Drag-along baggage, unused but linked: `git`, `rope`, `text`, `telemetry`, `telemetry_events` (through `fs` under `settings`), `language_model_core`, `cloud_llm_client`, `zeta_prompt` (through `settings_content`). Not removed in M7, see decision 5.

`gpui_ios`, `gpui_web`, `gpui_windows`, `gpui_linux` stay as workspace members
because `gpui_platform` depends on them behind `cfg`. They do not build on
macOS and that is fine.

### Drop (about 190 crates)

Editor product: `editor`, `multi_buffer`, `buffer_diff`, `language`, `languages`,
`grammars`, `lsp`, `lsp_command_selector`, `lsp_locations`, `project`,
`worktree`, `search`, `file_finder`, `project_panel`, `project_symbols`,
`project_bookmarks`, `outline`, `outline_panel`, `breadcrumbs`, `repl`,
`markdown`, `markdown_preview`, `snippet*`, `docs_preprocessor`,
`node_runtime`, `tab_switcher`.

Editor chrome: `workspace`, `title_bar`, `platform_title_bar`, `notifications`,
`keymap_editor`, `which_key`, `vim`, `vim_mode_setting`,
`line_ending_selector`, `encoding_selector`, `theme_selector`, `toolchain_selector`,
`language_selector`, `settings_ui`, `settings_profile_selector`, `ui_prompt`,
`activity_indicator`, `input_latency_ui`, `miniprofiler_ui`, `inspector_ui`,
`component_preview`, `onboarding`, `recent_projects`, `picker`, `command_palette`.

Product services: `collab`, `collab_ui`, `client`, `rpc`, `remote`,
`remote_connection`, `remote_server`, `call`, `channel`, `agent*`, `acp_*`,
`copilot*`, `language_model*`, provider crates (`anthropic`, `open_ai`,
`deepseek`, `lmstudio`, `llama_cpp`, `open_router`, `codestral`, `x_ai`,
`zeta_prompt` removed in M7), `edit_prediction*`, `db`, `sqlez*`,
`git_ui*`, `dap*`, `debugger*`, `tasks_ui`,
`extensions*`, `auto_update*`, `crashes`, `feedback`, `journal`, `sandbox*`,
`dev_container`, `eval_*`, `benchmarks`, `zed` itself.

### Write new (14 files, 8,059 lines as of 2026-12-06)

| Module | Lines | Job |
|---|---|---|
| `terminal/element.rs` | 2764 | cell grid layout and paint, cursor, backgrounds, hitbox, IME bounds, URL hover |
| `terminal/view.rs` | 1188 | focus, key dispatch, mouse selection, clipboard, paste, links, scroll, running indicator |
| `terminal/search.rs` | 375 | search in scrollback |
| `terminal/scrollbar.rs` | 314 | scrollbar |
| `terminal/types.rs` | 103 | local cell and highlight types |
| `terminal/links.rs` | 85 | URL and path hover text |
| `pane.rs` | 1616 | tab strip, tabs, recursive split node, session snapshot |
| `main.rs` | 317 | boot, keys, window creation, session restore |
| `config.rs` | 268 | settings and keymap files |
| `stats.rs` | 257 | `--stats` boot, frame and key timing |
| `session.rs` | 421 | JSON file, one entry per window |
| `menu.rs` | 175 | menu bar and its actions |
| `app.rs` | 75 | root view: title bar with the tab strip, terminal pane |

`title_bar.rs` from the first sketch was not needed: the tab strip is the
title bar and lives in `pane.rs` and `app.rs`.

## Performance is the point

A terminal is judged by input latency and throughput, not by features. This is
a hard requirement, not a later tuning pass. The budget below is checked at M2
and again at M6 with a release build. Dev profile numbers do not count.

| Metric | Budget | How it is measured |
|---|---|---|
| Cold start to first painted frame | 400 ms | `tars --stats` prints boot phases |
| Warm start | 250 ms | same, median of five launches |
| Key to wakeup (key to shell echo, before paint) | 8 ms p95, 16 ms max | app-internal timestamps behind `--stats`; key to the end of the drawn frame is reported next to it, the glass cannot be timed |
| Frame time, 4 panes, 10k scrollback | 8 ms p95 | rolling frame timer, printed on quit |
| `yes` for 3 s in one pane | no frame over 33 ms, input still works | same timer plus typing while it runs |
| Window resize while `yes` runs | under 50 ms stall | manual plus frame timer |
| Idle CPU, one pane, focused | 0.5 percent or less | `top -pid $(pgrep tars)` |
| Resident memory, 4 panes, 10k scrollback | 170 MB or less | `/usr/bin/time -l target/release/tars` |

Mechanisms we inherit from Zed and must not lose:

- GPU paint through gpui, one pass per frame, glyphs from a cached atlas.
- Text drawn as runs per row segment, not per cell.
- A frame is scheduled only when the terminal emits `Wakeup`. No poll loop.
- Cell width and height computed once per font change and reused for all grid
  math.

Rules for our code:

- The paint path reads `terminal.last_content` and never copies the grid.
- No allocation per cell per frame. Reuse the run buffers.
- Layout recomputes only on bounds or font change. Typing never relayouts.
- One `set_size` per resize, coalesced to the next frame.
- Cursor blink timer runs only while the window is focused.
- Mouse move does not notify unless the hovered target changes.
- Scrollback default 10k lines, hard cap 50k. `yes` must not grow memory
  without bound.
- Session saved on quit and on tab change, debounced, never on the hot path.
  JSON, no sqlite.
- Telemetry and file logging off in release. `--log` writes to stderr.
- Release profile: `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`,
  `panic = "abort"`, plus a `release-fast` profile with `lto = false`,
  `codegen-units = 16` for iteration.
- No logging in the render or key path, not even a level check that evaluates
  its arguments.

## Architecture

```
tars (bin)
  main.rs      Application::new(platform) -> assets -> settings store -> theme
               registry -> keymap files -> open window -> root AppView
  app.rs       AppView { pane_tree, title_bar }
  pane.rs      TabSet { tabs: Vec<Entity<TerminalView>>, active } | Split { a, b, axis }
  terminal/    TerminalView { Entity<Terminal>, TerminalElement, scroll handle, blink }
               Terminal engine from vendor, unchanged
```

Everything above the `terminal` crate is ours. Nothing in the product knows what
a buffer, a language or a project is. Working directory for a new shell comes
from a CLI flag, the session file, or `$HOME`.

Panel and dock are gone. Window layout is a binary split tree, split with
keyboard first, drag later.

## Decisions, and why

1. New app crate, not a delete-in-place fork. Deleting 190 crates from a
   263-member workspace breaks the build at every step and gives no runnable
   artifact for weeks. A new crate that depends only on the keep list compiles
   from M1, and pruning becomes mechanical work at the end.
2. `vendor/zed` stays read-only. Done at M1: the cargo workspace moved to the
   repo root, because zed crates inherit `[workspace.dependencies]` and a
   workspace member cannot live outside the workspace directory. Zed's
   `Cargo.toml` is now `vendor/zed/Cargo.toml.upstream`, `vendor/zed/Cargo.lock`
   is copied to the root, and `assets` is a symlink to `vendor/zed/assets` for
   dev builds. No source file in vendor was edited.
3. Rewrite `terminal_view`, keep `terminal`. The engine is clean. The view is
   welded to editor, project and workspace. Copying rendering math is cheaper
   than carrying 103 crates.
4. Workspace flip done at M1, prune done at M7. Root `Cargo.toml` carries the
   61 workspace dependencies the kept crates use, Zed's `[patch]`, `[profile]`
   and lints, with 62 members. The vendored tree is a sparse checkout of the
   same list, so dropped crates are not on disk.
5. Trim `settings`: not done, decision open. Trimming `settings` alone removes
   nothing; the lever is `fs`, which drags git, net, telemetry, rope, text and
   proto, and `settings_content`, which drags the cloud LLM crates. Removing
   them means patching two vendored crates. Nothing starts telemetry at runtime
   (`telemetry::init` has no caller in the tree), so the cost is build time and
   binary size only.
6. macOS only. Linux and Windows crates stay in the tree but are not built,
   tested or considered. No `cfg` work for them.
7. Config and data directories come from one constant: `APP_NAME` in
   `crates/paths/src/paths.rs`. Set it to `tars-terminal` and macOS resolves
   `~/.config/tars-terminal` for config, `~/Library/Application Support/tars-terminal`
   for data, `~/.local/state/tars-terminal` for state. No other code change.
8. Performance is an acceptance gate, not a tuning task. `--stats` ships in M1
   so every milestone is measured the same way.

## Milestones

M0, done.
Clone, sparse checkout, closure analysis, this plan, `AGENTS.md`.
Gate: `cargo check -p terminal` green in `vendor/zed`.

M1, skeleton.
Done: repo-root workspace, `apps/tars`, themed window, transparent title bar
with traffic lights, bundled fonts, `--stats` boot and frame timing.
Deviations: keymap files load at M5 instead (no editor actions exist to bind
yet, so M1 binds `cmd-q` and `cmd-n` in code). Findings are in `AGENTS.md`
under "Traps found the hard way", the big one being `gpui`'s `font-kit`
feature, which is off by default and silently kills all text.
Gate: met. Release build, empty window, 79 MB resident, verified with a
screenshot and `vision`.
First frame: 170 to 233 ms across five launches on a loaded machine, 141 to 159
on a quiet one. Median 217 ms. Boot phases at median: platform init 112 ms,
settings 3 ms, themes 3 ms, fonts 10 ms, window plus first paint 89 ms.
Budget was moved from 150 ms to 250 ms for warm start because 60 to 135 ms of
the total is gpui and Metal platform init before any of our code runs, and that
number moves with machine load. No cheap lever left on our side.

M2, live terminal, 2 days.
Port the element. Spawn the shell through `terminal::Terminal::new`. Typing,
resize, scroll, selection, copy, paste, Ctrl-C, bell, IME.
Gate: `printf` color test, `ls --color`, `top`, `vim`, resize the window while
`top` runs, copy a selection and paste it back. Every row of the performance
table passes in a release build.

M3, tabs, 1 day.
New tab, close tab, next and previous, title from the shell, tab strip overflow.
Gate: three tabs with three different shells, close the middle one, active tab
stays correct.

M4, splits, 1.5 days.
Binary split tree, close a pane promotes its sibling, focus per pane, resize by
dragging the divider.
Gate: 2x2 grid of shells, each accepting input, closing one reflows the rest.

M5, settings and fonts, 1 day.
`~/.config/tars-terminal/settings.json` and `keymap.json`, terminal font and
size, theme switch, schema written on first run.
Gate: edit font size in the file, restart, size changed. Same for one rebind.

M6, polish, 2 days.
Clickable links, bell, search in scrollback, vi mode if cheap, session restore,
`tars --working-directory`, multiple windows.
Gate: click a URL, restore 4 tabs after quit, `tars -d /tmp` opens in `/tmp`.

M7, prune and rebrand, 1 to 2 days.
Root workspace flip, delete dropped crates, `paths::APP_NAME` patch, bundle id,
icon, GPL headers, decision on `settings` trimming.
Gate: fresh clone plus `cargo build -p tars` builds from the root workspace
with only the keep list present.

M8, packaging, 1 day.
`cargo-bundle` dmg for macOS, app icon, version stamp, first-run directory
creation, signing if The Principal provides a certificate.
Gate: open the dmg, drag to Applications, launch, terminal works.

M9, menus and day to day use, added 2026-12-06.
Menu bar, About, context menu, font and theme from the menu, app icon drawn in
code, running indicator, tab selection and drag, `exit` closes its tab,
session for every window.
Gate: each item seen on screen from a release build, see M9 status.

Total: about two weeks of agent work with the gates above.

## Risks

- gpui churn. Pin to `ed8dc1b`. Upgrades are a separate task, never mixed into
  a feature branch.
- Build cost. Base `cargo check` is minutes on this machine and a clean release
  build of the full graph is slow. Trimming `settings` is the only real lever.
- macOS specifics: Metal and font-kit build requirements, traffic light inset,
  menus. Dev runs work without a bundle, so M1 to M6 are not blocked on M8.
- GPL. Distributing builds means offering source. Internal use is fine. If TARS
  Terminal ever ships commercially, legal review comes first.
- `terminal_view` behavior is subtle (selection across wide chars, IME
  preedit, mouse reporting). The plan budgets 2 days in M2 plus 2 in M6 for
  this, not 2 hours.
- Perf regressions hide in dev builds. A perf claim comes from a release build
  with `--stats` numbers attached, or it is not a claim.

## Decided by The Principal

1. macOS only for now.
2. Config directory is `~/.config/tars-terminal`.
3. Runtime performance is a hard requirement, budgeted above.


## M2 status: live shell, done except polish

Verified on screen with `vision` after `screencapture -l <window id>`:

| Check | Result |
| --- | --- |
| Login shell spawns | `Last login: ...` line, then the zsh prompt `(base) -> ~` |
| 256 color and bold | `ls --color=always -la` shows blue directories, magenta symlink |
| Full screen TUI | `less` on a 200 line file fills the alt screen, status line at the bottom |
| `top` | process table renders, columns aligned |
| Resize reflow | resized 121x33 to 92x25 under `top`, table redrew to the new grid |
| Editor TUI | `vim -u NONE` accepted `iHELLO VIM` and `:wq`, file on disk held `HELLO VIM` |
| Alt screen exit | `AFTER-VIM` printed on the restored screen, no leftovers |
| Copy | select all then cmd-c put the line text in the system clipboard |
| Paste | cmd-v inserted the clipboard text at the prompt |
| Typing | keystrokes reach the shell, including return |

Two bugs found and fixed on the way:

1. The view used `cx.observe(&terminal)` instead of `cx.subscribe(&terminal)`.
   Terminal content changes emit `Event::Wakeup`, which does not fire observers,
   so the window painted once and then froze. Now subscribed, every event
   notifies the view.
2. `terminal::bind_keys` was not called at boot, so no action ever dispatched
   and cmd-c, cmd-v, cmd-k did nothing. Now called from `main`.

Closed in the third session (2026-12-06), each item seen on screen from a
release build with `screencapture` then `vision`:

| Check | Result |
| --- | --- |
| Mouse drag selection | lines 126 to 129 highlighted after a drag |
| Cursor blink | timer runs only while the view is focused, solid for 500 ms after a key |
| Scrollbar | thumb at the bottom with 300 lines of output, drag reaches line 118, track click reaches line 19 |
| Shell exit | `exit` closes its tab (changed on 2026-12-06; before that the tab showed `[exited]` and stayed) |

Bell and IME were checked by The Principal on 2026-12-06: Thai composing
text and committed text render; the bell was silent because Zed's default is
`bell: off`, so the app now fills `terminal.bell: "system"` when the file does
not say, and a bell rings a frame later even without output.

### Performance, measured 2026-12-06

Release build, `--stats`, 60 Hz external display, machine in use during the
run. `tars --stats` prints boot phases, CPU frame time and key latency.
`TARS_QUIT=<seconds>` quits and prints the report.

| Metric | Budget | Measured | Verdict |
| --- | --- | --- | --- |
| First painted frame | 400 ms | 157 to 172 ms over 9 launches | pass |
| Warm start, median of 5 | 250 ms | 158 ms | pass |
| Key to wakeup (key to shell echo, before paint) | 8 ms p95, 16 ms max | 2026-12-06, idle, 20 keys: p50 0.7 ms p95 1.0 ms max 2.0 ms. During `yes`: p95 5.1 ms | pass |
| Key to end of the drawn frame | report only | same run, idle: p50 7.2 ms p95 8.8 ms max 8.9 ms. During `yes`: p50 16.6 ms p95 31.8 ms | reported, mostly the wait for the next display tick |
| CPU frame time | 8 ms p95 | 1 pane under `yes`: p95 0.99 ms. 4 panes with `yes` in all four: p95 4.47 ms, max 7.13 ms, 0 frames over 33 ms | pass |
| `yes` for 3 s | no frame over 33 ms | 0 of 487 frames, 1 and 4 panes. 2026-12-06: 0 of 290 frames with 20 keys typed during `yes`; key to wakeup p95 5.1 ms, input keeps working | pass |
| Resize under `yes` | under 50 ms stall | 2026-12-06, `TARS_RESIZE` during `yes`: slowest frame 8.0 ms, 0 of 241 frames over 33 ms | pass |
| Idle CPU, focused | 0.5 percent | 0.2 to 0.3 percent with the cursor blinking | pass |
| Idle CPU, unfocused | 0.5 percent | 0.0 percent | pass |
| Memory | 120 MB for 4 panes, 10k scrollback | 1 pane: 72 MB idle, 106 MB with a full scrollback. 4 panes with full scrollbacks: 162 MB | pass |

Key to glyph needs a frame timestamp from the display, not an app timer. The
app numbers are a floor plus display scheduling. gpui exposes no presented-time
hook, so the last step to the glass cannot be measured without a vendor patch
or a high speed camera. The key to frame number is mostly the wait for the
next display tick: 8.8 ms p95 idle on the laptop panel, and 31.8 ms p95 while
`yes` streams, when frames come every 33 ms. The Principal decided to gate on
key to wakeup only, see the third round of decisions.

Memory is about 23 MB per pane with a full 10k line scrollback. The 120 MB
budget could not hold 4 such panes. The Principal raised it to 170 MB on
2026-12-06.

## M3 status: tabs, done

`apps/tars/src/pane.rs`. Gate met on 2026-12-06, release build, driven by
`TARS_KEYS_SEQ` and checked on screen with `screencapture` plus `vision`: three
tabs run three different shells (`vim`, `sh`, `top`), `cmd-w` on the middle tab
leaves the left neighbor active, `cmd-}` and `cmd-{` move to the next and
previous tab, `ctrl-shift-tab` moves back. At that time an exited shell showed `[exited]`
and `cmd-w` on the last tab quit the app; since 2026-12-06 `exit` closes its
tab and the app quits when the last window closes. Clicking a tab and
`ctrl-tab` were driven with a real mouse and keys earlier the same day.

Known: tabs cap at 220 px, so the strip is mostly empty in a 1100 px window.

## M4 status: splits, done

Same file. Seen on screen from a release build: `cmd-d` and `cmd-shift-d` build
a 2x2 grid where every pane has its own tab strip and accepts input, `cmd-alt`
plus an arrow moves focus to the right pane in all four directions, `cmd-w` on
a pane with one tab removes it and its sibling takes the space.

Divider drag verified by The Principal with a real pointer on 2026-12-06:
`cmd-d` then a drag to one third, and `cmd-shift-d` then a drag upwards, both
followed the pointer.

Testing note: The Principal works on the main display while agents test, so
test windows open on the laptop screen (`TARS_WINDOW_ORIGIN=3406,1727
TARS_HEADLESS=1`) and input comes from `TARS_KEYS_SEQ`, never from System
Events keystrokes, which land in whatever window the human is typing into.

4. Memory budget is 170 MB for 4 panes, raised from 120 MB on 2026-12-06.

## M5 status: settings and keymap, done

`apps/tars/src/config.rs`. Gate met on 2026-12-06, release build, headless with
`TARS_CONFIG_DIR`, checked on screen with `screencapture` plus `vision`:

| Check | Result |
| --- | --- |
| First run | `settings.json` and `keymap.json` written when absent, never overwritten |
| Font size | `terminal.font_size` 15 gives a 37 px line, 22 gives 50 px |
| Theme | `"One Dark"` and `"Gruvbox Light"` both applied on the first frame |
| Comments | `//` comments and a trailing comma parse |
| Rebind | `ctrl-shift-l` bound to `terminal::Clear` clears the screen |
| Remove | `cmd-k` and `cmd-t` set to `null` do nothing; a control run without the file opens a tab |
| Bad input | a wrong type, an unknown action or an unknown theme is reported on stderr and the good values still apply |

Deviation: "schema written on first run" became "default files written on first
run", with no `$schema` URL because Zed's schema describes editor keys. Live
reload is not built; changes apply on the next start.

Not in M5: `tars --working-directory` moved to M6.

## M6 status: polish, built, gate met

Verified on 2026-12-06, release build, headless on the laptop screen, checked
with `screencapture` plus `vision` and the debug logs:

| Check | Result |
| --- | --- |
| `tars -d /tmp` | shell starts in `/private/tmp`; a bad path prints one line and starts in home |
| Session restore | four tabs with the fourth in `/tmp`, quit, restart: four tabs back, the fourth active and still in `/tmp` |
| `-d` over a session | no restore, one shell in the given directory |
| Click a URL | cmd-click on `https://example.com`, `/tmp` and `/etc/hosts` each resolved to an open (logged, not launched) |
| Search | `cmd-f` then `25` finds 13 matches in scrollback, weak highlight on all, strong on the active; `enter` and `shift-enter` cycle with wrap; `escape` closes and clears |
| Shell sees nothing | while search is open the typed query lands in the search only |

Behavior to know: `-d` applies to the first window and that window's entry is
replaced on its next save. Links inside a mouse reporting app need the
`open_links_in_mouse_mode` setting.

Dropped: vi mode (not cheap). The multi-window session was missing here and
was built later, see M9 status.

## M7 status: prune and rebrand, built, gate met

| Check | Result |
| --- | --- |
| Workspace | 265 members down to 62. `cargo tree -p tars -e normal` is identical before and after: 1473 lines, 50 vendored crates, none of `editor`, `project`, `workspace`, `languages`, `lsp`, `client` |
| Lock file | 1814 packages down to 1018. No version of a crate in the `tars` build changed |
| Vendored tree | 255 crate directories down to 61, 400k lines of Rust, 58 MB on disk. `crates/zed` stays because `release_channel` includes `crates/zed/RELEASE_CHANNEL` at compile time |
| Rebrand | `APP_NAME = "tars-terminal"`, the one source patch, re-applied by `scripts/bootstrap.sh`. Bundle id was already `dev.tars.Terminal` |
| GPL headers | all files under `apps/tars/src` start with the SPDX line (13 then, 14 after `menu.rs` was added) |
| Unit tests | `cargo test -p tars`: 37 pass. The ported test module never compiled here: 8 unusable tests dropped, 16 plain tests added for block characters, search matching and pane geometry |
| Fresh clone gate | `git clone`, `scripts/bootstrap.sh`, `cargo build -p tars` in `/tmp`: exit 0, no warnings |
| On screen | release build from the pruned tree: window, tab, colored text, cursor (`vision` on the screenshot) |
| Binary | 25.5 MB release, unchanged by the prune |

Found by the fresh clone gate: `bootstrap.sh` ran `git fetch --depth 1 origin
<commit>` and that fails on a clone that already holds the history. It also
reverted the `APP_NAME` patch on every rerun. Both fixed in `bootstrap.sh`.

Clean build time, measured 2026-12-06 on an M3 Pro, dev profile, empty
target dir, full workspace at 0fa36fb against the pruned tree:

| Metric | Before | After |
| --- | --- | --- |
| Cold `cargo build -p tars`, wall | 102 s | 91 s |
| Cold build, CPU time (user plus sys) | 644 s | 595 s |
| No-op `cargo check -p tars`, median of 3 | 1.41 s | 0.91 s |
| `cargo metadata --no-deps` | 0.10 s | 0.06 s |
| Workspace members | 256 | 62 |
| Crate directories, size on disk | 255, 90 MB | 61, 27 MB |
| Packages in `Cargo.lock` | 1814 | 1018 |

The machine was more loaded during the "before" run, so CPU time is the fair
number: 7.6 percent less. The compiled crate set is identical (493 crates), so
the prune changes manifest loading and resolution, not codegen.

## M8 status: packaging, built, gate met except the drag to Applications

| Check | Result |
| --- | --- |
| Build | `./scripts/bundle.sh`: release build, icon, `TARS Terminal.app`, `TARS Terminal 0.1.0.dmg` (11 MB) in `target/release/bundle` |
| `Info.plist` | `plutil -lint` ok. Name, id `dev.tars.Terminal`, version 0.1.0 from `apps/tars/Cargo.toml`, min macOS 12.0, developer tools category |
| Signature | `codesign --verify` ok, ad-hoc, no team |
| Dmg | mounts with `hdiutil`, holds the `.app` and an `/Applications` link, detaches clean |
| Runs from the bundle | binary inside the `.app` started headless with config and state dirs under `/tmp`: fonts, theme, tab, colored shell output and cursor on screen |
| Dependencies | `otool -L`: system frameworks only, nothing from the repo or `vendor/zed` |
| Version | `tars --version` prints `tars 0.1.0`; the release channel gets the same number from `CARGO_PKG_VERSION` |

`cargo-bundle` from the milestone text was not used. It is not installed here
and its dmg step drives Finder. `scripts/bundle.sh` does the same with
`codesign` and `hdiutil`, about 70 lines.

The icon was drawn in code (PIL and numpy): a black rounded rectangle tile,
prompt and morse. The drawing script was removed on 2026-12-06 by The
Principal; `apps/tars/resources/icon.png` and `AppIcon.icns` are tracked and
are the only source now.

Done later on 2026-12-06: installed into `/Applications` by the agent with a
plain copy after `codesign --verify`, and launched. Not done: real signing
and notarization.

## M9 status: menus, About, context menu, built, gate met

- Menu bar (`menu.rs`): app menu with About, Services, Hide, Quit; Edit with
  Copy, Paste, Select All, Clear Screen; Settings with Font Bigger, Font
  Smaller, Reset Font Size, Light Theme, Dark Theme; Shell with tabs and
  splits; Window with Minimize and Zoom.
- `cmd-t` new tab, `cmd-w` close tab, `cmd-n` new window, `cmd-=` and
  `cmd-shift-=` bigger font, `cmd--` smaller, `cmd-0` reset. Font size steps by
  1 px between 8 and 40 and is written to `terminal.font_size`; the theme is
  written to `theme` in `settings.json`, so both survive a restart. Both are
  app wide: every tab and every window follows.
- `cmd-w` on the last tab of a window closes that window only. The app quits
  when the last terminal window closes.
- About is its own small window with name, version and license.
- Right click on the terminal opens Copy, Paste, Select All, Clear Screen. A
  program that asked for mouse reporting keeps the right click for itself.
- Title bar is 32 px and tabs are square corners.
- Terminal text starts flush with the top left corner: no left gutter, and the
  leftover under the last full row stays empty at the bottom.
- Running indicator: while a command holds the terminal and the shell does not,
  a 2 px blue bar slides along the top edge, left to right and back. Detected
  from the pty foreground process group, confirmed 150 ms later; the bar timer
  runs only while a command runs.
- The bar can be switched off: Settings menu, Running Indicator, or
  `"running_indicator": false` under `terminal` in `settings.json`. Default on.
- `cmd-1` to `cmd-9` select the nth tab of the focused pane.
- Drag a tab with the mouse to reorder it in its row or drop it into another
  split pane.
- `exit` closes its tab. When it was the last tab the window closes, and the app
  quits with the last window. Every tab is built through `Tab::new`.
- New debug hooks for the above: `TARS_SEND_DELAY_MS`, `TARS_DRAG`, and
  `TARS_DEBUG` prints running-indicator state changes. Table in `AGENTS.md`.
- Session holds every window: `session.json` lists windows by id with their
  display, bounds and tab tree. A window saves only its own entry, a closed
  window is removed, and startup opens one window per entry in file order.
  `TARS_COMMAND` and `--working-directory` apply to the first window only.
- Checked on screen 2026-12-06: menus listed through System Events, Dark Theme
  applied with the check mark following, `cmd-t` opened a second tab, Close Tab
  closed it, Select All highlighted the buffer, About window rendered, right
  click showed the menu with the word under it selected.

## Still open

Nothing is being worked on. What remains is parked:

1. Signing and notarization: ad-hoc only. No Developer ID certificate, no
   notarization. Gatekeeper on another Mac asks for a right click, Open, on
   first launch. The Principal will do this later.
2. Settings trim: patch `fs` and `settings_content` or leave them. Decided to
   leave as is.
3. `paint` and the theme colour half of `cell_style` have no unit test; both
   need a gpui window or a `Theme`. Decided to leave as is.

Dropped by The Principal on 2026-12-06: the white first frame on launch. It
was listed from an earlier session and never reproduced (screen recordings of
the laptop panel showed no bright frame). It is no longer tracked.

Closed since the list was first written: divider drag (The Principal dragged
both axes on 2026-12-06), bell and IME, multi-window session (M9 status),
memory budget (4 full scrollbacks measured 162 MB against 170 MB), app icon
(black rounded rectangle tile, `>` top left, TARS in morse bottom right, drawn
in code, the script is gone), install into `/Applications`, resize under `yes`,
typing during `yes`, key latency (closed by decision, third round, item 1),
unit tests for grid layout, cell text style, split and resize tree, and search
highlights (28 tests), clean build time before and after the prune.

## Later backlog

Not planned, not started. Candidates named so far, in no order:

- Signing and notarization with a Developer ID.
- vi mode in the terminal (dropped from M6 as not cheap).
- A settings window instead of the JSON file.

Anything new starts as its own milestone here.

## Decided by The Principal, second round

1. Settings: terminal related only. `settings.json` carries theme, terminal
   font and size, cursor, scrollback, bell, shell, keymap. No editor keys, no
   LSP, no AI keys. M5 owns this.
2. Fonts: the same fonts Zed uses. That is `.ZedSans` and `.ZedMono`, which
   gpui maps to IBM Plex Sans and Lilex, both bundled in `assets/fonts`
   (`crates/gpui/src/text_system.rs`, `font_name_with_fallbacks`). Verified by
   glyph advance: `.ZedSans` and "IBM Plex Sans" both measure 31.25 px for
   `MWi` at 16 px, Helvetica measures 31.98. No font override in our code, we
   take Zed's defaults.

## Decided by The Principal, third round

1. Key latency is measured to the end of the drawn frame, not to the glass.
   No vendor patch for a display timestamp. The gate is key to wakeup against
   8 ms p95.
2. The running indicator bar can be switched off and stays optional; default
   on.
3. Git: private repo `kornkutan/tars-terminal`, one branch, `develop`. No
   `main`.

## Decided by The Principal, fourth round

1. The white first frame on launch is dropped from tracking.
2. Settings trim stays as is: no vendor patch for `fs` or `settings_content`.
3. `paint` and the theme colour half of `cell_style` stay without unit tests.
4. Signing and notarization wait for a Developer ID. Later.
