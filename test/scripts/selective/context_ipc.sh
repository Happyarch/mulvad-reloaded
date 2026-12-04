#!/usr/bin/env bash
# Exercise the desktop daemon's local RPC in the networkless test guest.
set -euo pipefail

if ! grep -qw 'mullvad_selective_lab=1' /proc/cmdline ||
    [[ ! -f /resources/relays.json || ! -f /resources/ca.crt ]]; then
    echo 'Run this script with run-arch-vm.sh and the upstream daemon resources.' >&2
    exit 2
fi

export MULLVAD_RESOURCE_DIR=/resources
export MULLVAD_SETTINGS_DIR=/run/mullvad-test/settings
export MULLVAD_CACHE_DIR=/run/mullvad-test/cache
export MULLVAD_LOG_DIR=/run/mullvad-test/logs
export MULLVAD_RPC_SOCKET_PATH=/run/mullvad-test/management.sock
mkdir -p /run/mullvad-test "$MULLVAD_SETTINGS_DIR" "$MULLVAD_CACHE_DIR" "$MULLVAD_LOG_DIR"
start_daemon() {
    mullvad-daemon --disable-log-to-file -v >> /run/mullvad-test/daemon.log 2>&1 &
    daemon=$!
    for (( attempt = 0; attempt < 100; attempt++ )); do
        [[ ! -S "$MULLVAD_RPC_SOCKET_PATH" ]] || return 0
        kill -0 "$daemon"
        sleep 0.1
    done
    return 1
}

cleanup() {
    local result=$?
    if (( result != 0 )); then
        cat /run/mullvad-test/daemon.log >&2
    fi
    kill "$daemon" 2>/dev/null || true
    wait "$daemon" || true
}
trap cleanup EXIT
start_daemon
namespace=/run/netns/mullvad-reloaded-selective
[[ -f "$namespace" ]]
namespace_id=$(stat -Lc '%d:%i' "$namespace")
grep -F 'Selective namespace baseline verified' /run/mullvad-test/daemon.log

standard=$(mullvad status --json)
[[ "$standard" == "$(mullvad --context standard status --json)" ]]
mullvad --context selective status | grep -F 'Selective VPN is not available'
if mullvad --context selective connect 2> /run/mullvad-test/rejected.log; then
    echo 'Selective connect unexpectedly succeeded.' >&2
    exit 1
fi
grep -F 'Selective VPN commands are unavailable' /run/mullvad-test/rejected.log
selective=(mullvad --context selective relay)
[[ "$("${selective[@]}" rotation-interval get)" == 86400 ]]
relay=$(python3 -c '
import json
relay = json.load(open("/resources/relays.json"))["wireguard"]["relays"][0]
print(*relay["location"].split("-"), relay["hostname"])
')
read -r -a relay_id <<< "$relay"
"${selective[@]}" preferred add "${relay_id[@]}"
"${selective[@]}" rotation-interval set 7200
kill "$daemon"
wait "$daemon"
# An existing namespace must survive restart unchanged, including an unexpected
# route. The daemon must reject the baseline instead of flushing or replacing it.
ip -n mullvad-reloaded-selective route add blackhole 203.0.113.0/24
start_daemon
[[ "$(stat -Lc '%d:%i' "$namespace")" == "$namespace_id" ]]
ip -n mullvad-reloaded-selective route show | grep -F 'blackhole 203.0.113.0/24'
grep -F 'Selective namespace unavailable: namespace contains routes' /run/mullvad-test/daemon.log
mullvad --context selective status | grep -F 'Selective VPN is not available'
[[ "$("${selective[@]}" preferred list)" == "$relay" ]]
[[ "$("${selective[@]}" rotation-interval get)" == 7200 ]]
"${selective[@]}" preferred remove "${relay_id[@]}"
[[ -z "$("${selective[@]}" preferred list)" ]]
[[ "$standard" == "$(mullvad status --json)" ]]
printf 'Standard compatibility, Selective status and settings persistence passed\n'
