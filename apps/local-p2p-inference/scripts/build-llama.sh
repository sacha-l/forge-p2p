#!/usr/bin/env bash
# Build llama.cpp with RPC backend. Binaries stay under .cache/ (not git).
#
# Security: builds before b12658 are affected by CVE-2026-137567 (critical
# unauthenticated OOB write in ggml RPC). This script pins >= b12658.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
CACHE="${LLAMA_CACHE:-$REPO_ROOT/.cache}"
SRC="${LLAMA_SRC:-$CACHE/llama.cpp}"
# Minimum safe tag for RPC (CVE-2026-137567). Override with LLAMA_TAG=master for tip.
MIN_TAG="b12658"
TAG="${LLAMA_TAG:-b12699}"

mkdir -p "$CACHE"
if [[ ! -d "$SRC/.git" ]]; then
  git clone --depth 1 --branch "$TAG" https://github.com/ggml-org/llama.cpp.git "$SRC"
else
  git -C "$SRC" fetch --depth 1 origin tag "$TAG" 2>/dev/null \
    || git -C "$SRC" fetch --depth 1 origin "$TAG"
  git -C "$SRC" checkout -f "$TAG"
fi

# Soft check: refuse known-bad tags if someone forces an old LLAMA_TAG.
case "$TAG" in
  b[0-9]*)
    num="${TAG#b}"
    if [[ "$num" =~ ^[0-9]+$ ]] && (( num < 12658 )); then
      echo "ERROR: llama.cpp $TAG is older than $MIN_TAG (CVE-2026-137567)." >&2
      echo "Set LLAMA_TAG=$MIN_TAG or newer." >&2
      exit 1
    fi
    ;;
esac

echo "Building llama.cpp @ $(git -C "$SRC" describe --tags --always) (need >= $MIN_TAG)"

# Prefer GCC: some environments default CXX to clang++, which then fails to
# find -lstdc++ unless the GCC lib path is on the link line.
export CC="${CC:-gcc}"
export CXX="${CXX:-g++}"

cmake -S "$SRC" -B "$SRC/build" -DGGML_RPC=ON -DGGML_NATIVE=OFF -DCMAKE_BUILD_TYPE=Release
# Upstream binary is ggml-rpc-server (formerly rpc-server). llama-server backs
# the interactive web UI (main --interactive); llama-cli backs one-shot runs.
JOBS="$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4)"
cmake --build "$SRC/build" -j"$JOBS" --target ggml-rpc-server llama-cli llama-server

echo "binaries:"
ls -lh "$SRC/build/bin/ggml-rpc-server" "$SRC/build/bin/llama-cli" "$SRC/build/bin/llama-server"
