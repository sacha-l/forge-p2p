# Shared paths and helpers for local-p2p-inference scripts.
# Source from other scripts:  # shellcheck source=lib.sh
#   source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
#
# shellcheck shell=bash

lpi_root() {
  local here
  here="$(cd "$(dirname "${BASH_SOURCE[1]}")/.." && pwd)"
  printf '%s\n' "$here"
}

lpi_repo_root() {
  local root
  root="$(lpi_root)"
  cd "$root/../.." && pwd
}

# Sets: LPI_ROOT LPI_REPO_ROOT LPI_CACHE LPI_LLAMA_SRC LPI_BIN_DIR LPI_MODEL
lpi_init_paths() {
  LPI_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  LPI_REPO_ROOT="$(cd "$LPI_ROOT/../.." && pwd)"
  LPI_CACHE="${LLAMA_CACHE:-$LPI_REPO_ROOT/.cache}"
  LPI_LLAMA_SRC="${LLAMA_SRC:-$LPI_CACHE/llama.cpp}"
  LPI_BIN_DIR="${LLAMA_BIN_DIR:-$LPI_LLAMA_SRC/build/bin}"
  LPI_MODEL="${MODEL:-$LPI_CACHE/models/tiny.gguf}"
}

lpi_need_bin() {
  local name="$1"
  local dir="${2:-$LPI_BIN_DIR}"
  if [[ -x "$dir/$name" ]]; then
    return 0
  fi
  if [[ "$name" == "ggml-rpc-server" && -x "$dir/rpc-server" ]]; then
    return 0
  fi
  return 1
}

lpi_free_port() {
  local port="$1"
  local pids=""
  local ss_bin=""
  if command -v ss >/dev/null 2>&1; then
    ss_bin="$(command -v ss)"
  elif [[ -x /usr/sbin/ss ]]; then
    ss_bin="/usr/sbin/ss"
  fi
  if [[ -n "$ss_bin" ]]; then
    pids="$("$ss_bin" -ltnp 2>/dev/null | awk -v p=":$port" '$4 ~ p {print}' | grep -oE 'pid=[0-9]+' | cut -d= -f2 | sort -u || true)"
  fi
  if [[ -z "$pids" ]]; then
    return 0
  fi
  # Caller may override log tag.
  if declare -F log >/dev/null 2>&1; then
    log "freeing port $port (stale pid(s): $pids)"
  fi
  # shellcheck disable=SC2086
  kill -TERM $pids 2>/dev/null || true
  sleep 0.3
  # shellcheck disable=SC2086
  kill -KILL $pids 2>/dev/null || true
}
