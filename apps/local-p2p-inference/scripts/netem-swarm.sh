#!/usr/bin/env bash
# Optional real-NIC impairment for laptop/drone-mesh experiments.
# Requires root + `tc` (iproute2). Not used in CI — prefer the userspace
# lossy proxy tests (`cargo test --test swarm_mesh`).
set -euo pipefail

IFACE="${1:-}"
ACTION="${2:-add}"
DELAY="${DELAY:-100ms}"
JITTER="${JITTER:-50ms}"
LOSS="${LOSS:-5%}"

usage() {
  cat <<EOF
Usage: sudo $0 <iface> [add|del|show]

Environment:
  DELAY   default 100ms
  JITTER  default 50ms
  LOSS    default 5%

Example (impair eth0 toward the helper):
  sudo DELAY=150ms LOSS=10% $0 eth0 add
  # run local-p2p-inference demo / two-laptop steps
  sudo $0 eth0 del
EOF
}

if [[ -z "$IFACE" || "$IFACE" == "-h" || "$IFACE" == "--help" ]]; then
  usage
  exit 1
fi

case "$ACTION" in
  add)
    tc qdisc replace dev "$IFACE" root netem delay "$DELAY" "$JITTER" loss "$LOSS"
    tc qdisc show dev "$IFACE"
    ;;
  del)
    tc qdisc del dev "$IFACE" root 2>/dev/null || true
    echo "removed netem on $IFACE (if any)"
    ;;
  show)
    tc qdisc show dev "$IFACE"
    ;;
  *)
    usage
    exit 1
    ;;
esac
