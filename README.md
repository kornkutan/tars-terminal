# TARS Terminal

A terminal emulator built on Zed's core, with the editor removed. macOS only.

```
./scripts/bootstrap.sh          # fetch vendor/zed at the pinned commit
cargo run --release -p tars     # the product
cargo run --release -p tars -- --stats   # boot and frame timings
```

## Settings

`~/.config/tars-terminal/settings.json` and `keymap.json`, both written on
first run. Comments and trailing commas are allowed. Changes apply on the next
start. Keys this app uses:

- `theme`: a bundled theme name such as `"One Dark"`, or
  `{ "mode": "light" | "dark" | "system", "light": "One Light", "dark": "One Dark" }`
- `terminal.font_family`, `terminal.font_size`, `terminal.line_height`
- `terminal.cursor_shape`: `block`, `bar`, `underline` or `hollow`
- `terminal.blinking`: `off`, `on` or `terminal_controlled`
- `terminal.bell`: `system` or `off`
- `terminal.shell`, `terminal.env`
- `terminal.option_as_meta`, `terminal.scroll_multiplier`
- `terminal.max_scroll_history_lines`: default 10000, capped at 50000

Other keys are ignored. A mistake in the file is printed to stderr when the app
starts from a terminal.

Keymap example, rebinding and removing:

```json
[
  {
    "context": "Terminal",
    "bindings": {
      "cmd-k": null,
      "ctrl-shift-l": "terminal::Clear"
    }
  }
]
```

`null` removes a binding. Terminal actions are `terminal::Clear`, `Copy`,
`Paste`, `SelectAll`, `ScrollToTop`, `ScrollToBottom`, `ScrollLineUp`,
`ScrollLineDown`, `ScrollPageUp`, `ScrollPageDown`. App actions are
`tars::NewTab`, `CloseTab`, `NextTab`, `PreviousTab`, `SplitRight`, `SplitDown`.

Docs:
- `AGENTS.md` agent work instructions, hard rules, traps found the hard way
- `PLAN.md` milestones, keep and drop lists, performance budget, risks
- `PATCHES.md` every edit made inside `vendor/zed`
- `scripts/bootstrap.sh` rebuilds the vendored tree from upstream

License GPL-3.0-or-later, because `terminal`, `ui` and `theme` are GPL-3.0.
