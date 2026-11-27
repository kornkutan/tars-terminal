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
  git -C "$ROOT/vendor/zed" sparse-checkout set crates assets tooling extensions Cargo.toml Cargo.lock rust-toolchain.toml
fi

git -C "$ROOT/vendor/zed" fetch --depth 1 origin "$COMMIT"
git -C "$ROOT/vendor/zed" checkout "$COMMIT"

if [ ! -e "$ROOT/vendor/zed/Cargo.toml.upstream" ]; then
  mv "$ROOT/vendor/zed/Cargo.toml" "$ROOT/vendor/zed/Cargo.toml.upstream"
fi

ln -sfn vendor/zed/assets "$ROOT/assets"
echo "vendor/zed at $(git -C "$ROOT/vendor/zed" rev-parse --short HEAD)"
