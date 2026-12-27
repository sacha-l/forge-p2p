#!/usr/bin/env bash
# One-shot setup for the local-p2p-inference demo:
#   1) build llama.cpp with GGML_RPC=ON (>= b12658)
#   2) download a small GGUF into .cache/models/
#
# After this succeeds:
#   ./scripts/demo.sh                 # one-shot llama-cli prompt
#   INTERACTIVE=1 ./scripts/demo.sh   # web UI at http://127.0.0.1:8081
set -euo pipefail

# shellcheck source=lib.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib.sh"
lpi_init_paths
ROOT="$LPI_ROOT"

echo "[setup] building llama.cpp (RPC)…"
"$ROOT/scripts/build-llama.sh"

echo "[setup] fetching demo model…"
"$ROOT/scripts/fetch-model.sh"

echo
echo "[setup] ready."
echo "  One-shot:     ./scripts/demo.sh"
echo "  Interactive:  INTERACTIVE=1 ./scripts/demo.sh"
echo "                then open http://127.0.0.1:8081"
echo
echo "Trusted LAN / localhost only — llama.cpp RPC has no auth or encryption."
