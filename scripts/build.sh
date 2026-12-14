#!/usr/bin/env bash
# Builds the release binary: web interface first (Bun and Vite), then one static
# musl binary with the interface inside. Fails if the size budget is broken.
set -euo pipefail
cd "$(dirname "$0")/.."

(cd web && bun install --frozen-lockfile >/dev/null && bun run build)
cargo build --release --locked --target x86_64-unknown-linux-musl

bin=target/x86_64-unknown-linux-musl/release/litepanel
mkdir -p dist
cp "$bin" dist/litepanel-x86_64-linux
size=$(stat -c %s dist/litepanel-x86_64-linux)
echo "binary: $((size / 1024)) KB"
if [ "$size" -gt $((15 * 1024 * 1024)) ]; then
  echo "binary is over the 15 MB budget" >&2
  exit 1
fi
