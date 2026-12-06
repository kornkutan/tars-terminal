#!/usr/bin/env bash
set -euo pipefail

# Rebuilds vendor/zed from upstream at the pinned commit. Safe to rerun.
UPSTREAM=https://github.com/zed-industries/zed.git
COMMIT=ed8dc1b
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

if [ ! -d "$ROOT/vendor/zed/.git" ]; then
  mkdir -p "$ROOT/vendor"
  git clone --filter=blob:none --no-checkout "$UPSTREAM" "$ROOT/vendor/zed"
  git -C "$ROOT/vendor/zed" sparse-checkout init --cone
  # Only what the tars build closure needs, see PATCHES.md. crates/zed stays
  # because release_channel includes crates/zed/RELEASE_CHANNEL at compile time.
  SPARSE="assets \
    crates/askpass crates/assets crates/bench_metrics crates/clock crates/cloud_llm_client crates/collections \
    crates/component crates/file_content crates/fs crates/git crates/gpui crates/gpui_apple crates/gpui_ios \
    crates/gpui_linux crates/gpui_macos crates/gpui_macros crates/gpui_platform crates/gpui_shared_string \
    crates/gpui_util crates/gpui_web crates/gpui_wgpu crates/gpui_windows crates/http_client crates/http_client_tls \
    crates/icons crates/language_model_core crates/menu crates/migrator crates/net crates/path crates/paths \
    crates/proto crates/refineable crates/release_channel crates/reqwest_client crates/rope crates/scheduler \
    crates/settings crates/settings_content crates/settings_json crates/settings_macros crates/sum_tree \
    crates/syntax_theme crates/task crates/telemetry crates/telemetry_events crates/terminal crates/terminal_view \
    crates/text crates/theme crates/theme_settings crates/ui crates/ui_macros crates/util crates/util_macros \
    crates/zed crates/zed_actions crates/zeta_prompt crates/zlog crates/ztracing crates/ztracing_macro tooling/perf"
  git -C "$ROOT/vendor/zed" sparse-checkout set $SPARSE Cargo.toml Cargo.lock rust-toolchain.toml
fi

# The clone already holds the history; fetch only when the pin is missing.
if ! git -C "$ROOT/vendor/zed" cat-file -e "$COMMIT^{commit}" 2>/dev/null; then
  git -C "$ROOT/vendor/zed" fetch --filter=blob:none origin
fi
git -C "$ROOT/vendor/zed" checkout "$COMMIT"

# The one source patch, see PATCHES.md. checkout above may have reverted it.
sed -i '' 's/^pub const APP_NAME: &str = "Zed";/pub const APP_NAME: \&str = "tars-terminal";/' \
  "$ROOT/vendor/zed/crates/paths/src/paths.rs"
grep -q 'APP_NAME: &str = "tars-terminal"' "$ROOT/vendor/zed/crates/paths/src/paths.rs"

if [ ! -e "$ROOT/vendor/zed/Cargo.toml.upstream" ]; then
  mv "$ROOT/vendor/zed/Cargo.toml" "$ROOT/vendor/zed/Cargo.toml.upstream"
fi

ln -sfn vendor/zed/assets "$ROOT/assets"
echo "vendor/zed at $(git -C "$ROOT/vendor/zed" rev-parse --short HEAD)"
