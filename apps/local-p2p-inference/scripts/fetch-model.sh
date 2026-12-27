#!/usr/bin/env bash
# Download the catalog demo GGUF and verify SHA-256 via the Rust CLI
# (single hasher — do not reimplement the check in bash).
set -euo pipefail

# shellcheck source=lib.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"
lpi_init_paths

ID="${MODEL_ID:-tiny}"

cd "$LPI_ROOT"
if [[ -x "$LPI_ROOT/target/release/local-p2p-inference" ]]; then
  APP="$LPI_ROOT/target/release/local-p2p-inference"
elif [[ -x "$LPI_ROOT/target/debug/local-p2p-inference" ]]; then
  APP="$LPI_ROOT/target/debug/local-p2p-inference"
else
  echo "building local-p2p-inference so models fetch can hash-check…"
  cargo build --release
  APP="$LPI_ROOT/target/release/local-p2p-inference"
fi

"$APP" models fetch "$ID"
ls -lh "$LPI_MODEL"
