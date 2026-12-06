# Patches inside vendor/zed

Upstream commit: `ed8dc1b`. Every change we make to vendored Zed source is one
line here. If it is not listed, it did not happen.

| When | File | Change | Why |
|---|---|---|---|
| M1 | `Cargo.toml` | renamed to `Cargo.toml.upstream` | the cargo workspace root moved to the repo root and two workspace roots cannot nest. The file stays for reference and for copying workspace tables |
| M1 | `Cargo.lock` | copied to the repo root | the root workspace needs its own lock |
| M7 (planned) | `crates/paths/src/paths.rs` | `APP_NAME = "tars-terminal"` | upstream documents this const as the fork hook; gives `~/.config/tars-terminal` and `~/Library/Application Support/tars-terminal` |
| M7 (planned) | root `Cargo.toml` | drop the 190 unused members and delete their crate dirs | the prune |

| M5 (avoided) | `crates/paths/src/paths.rs` | not patched | settings and keymap paths live in `apps/tars/src/config.rs`; the `APP_NAME` patch is still needed in M7 for the data and state directories |

No source file inside `vendor/zed` has been edited so far.
