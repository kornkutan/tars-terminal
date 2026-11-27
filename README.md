# TARS Terminal

A terminal emulator built on Zed's core, with the editor removed. macOS only.

```
./scripts/bootstrap.sh          # fetch vendor/zed at the pinned commit
cargo run --release -p tars     # the product
cargo run --release -p tars -- --stats   # boot and frame timings
```

Docs:
- `AGENTS.md` agent work instructions, hard rules, traps found the hard way
- `PLAN.md` milestones, keep and drop lists, performance budget, risks
- `PATCHES.md` every edit made inside `vendor/zed`
- `scripts/bootstrap.sh` rebuilds the vendored tree from upstream

License GPL-3.0-or-later, because `terminal`, `ui` and `theme` are GPL-3.0.
