#!/usr/bin/env bash
# Download a small GGUF suitable for the demo. Model files are NOT committed.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
CACHE="${LLAMA_CACHE:-$REPO_ROOT/.cache}"
OUT_DIR="${OUT_DIR:-$CACHE/models}"
# ~400MB Q4_K_M TinyLlama — small enough for CPU RPC demos.
URL="${MODEL_URL:-https://huggingface.co/TheBloke/TinyLlama-1.1B-Chat-v1.0-GGUF/resolve/main/tinyllama-1.1b-chat-v1.0.Q4_K_M.gguf}"
OUT="${MODEL:-$OUT_DIR/tiny.gguf}"

mkdir -p "$OUT_DIR"
if [[ -f "$OUT" ]]; then
  echo "model already present: $OUT"
  exit 0
fi

echo "downloading $URL"
echo "       into $OUT"
tmp="${OUT}.partial"
curl -L --fail --progress-bar -o "$tmp" "$URL"
mv "$tmp" "$OUT"
ls -lh "$OUT"
