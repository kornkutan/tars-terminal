# Patches inside vendor/zed

Upstream commit: `ed8dc1b`. Every change we make to vendored Zed source is one
line here. If it is not listed, it did not happen.

| When | File | Change | Why |
|---|---|---|---|
| M1 | `Cargo.toml` | renamed to `Cargo.toml.upstream` | the cargo workspace root moved to the repo root and two workspace roots cannot nest. The file stays for reference and for copying workspace tables |
| M1 | `Cargo.lock` | copied to the repo root | the root workspace needs its own lock |
| M7 | `crates/paths/src/paths.rs` | `APP_NAME = "tars-terminal"` | upstream documents this const as the fork hook; gives `~/.config/tars-terminal` and `~/Library/Application Support/tars-terminal`. `scripts/bootstrap.sh` re-applies it after every checkout |
| M7 | sparse checkout | 61 crate directories plus `assets` and `tooling/perf`, from 255 crates | the prune. No source edit: dropped directories are left out of the checkout, the list lives in `scripts/bootstrap.sh` |
| M7 | root `Cargo.toml` | 62 members instead of 265, 61 path entries in `[workspace.dependencies]` | cargo needs every crate using `workspace = true` to be a member; the list is the build closure of `tars` plus crates that only other targets, dev builds or the lock file need |
| M5 | `crates/settings/src/settings_store.rs` | not patched | settings and keymap paths live in `apps/tars/src/config.rs`, through the `SettingsStore::set_user_settings` hook |

Exactly one source line inside `vendor/zed` is edited: `APP_NAME`.
