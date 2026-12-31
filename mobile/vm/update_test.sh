#!/usr/bin/env bash
# After `bootc switch` in the virtual phone (scripts/vm.sh update): starts into
# the update, rolls back, and starts again. Says each step as it happens, and
# gives up when a start takes over 8 minutes.
set -uo pipefail
vm="$(cd "$(dirname "$0")/.." && pwd)/scripts/vm.sh"
log="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}/out/vm/console.log"
say() { echo "$(date +%T) $*"; }
running() { [[ "$(podman inspect -f '{{.State.Running}}' wados-phone-vm 2> /dev/null)" == true ]]; }
down() { local i; for i in $(seq 120); do running || return 0; sleep 2; done; say "FAIL: it didn't shut down"; exit 1; }
up() {
    local t=${SECONDS}; say "starting"; "${vm}" start > "${log%/*}/start.log" 2>&1 &
    sleep 10
    while ((SECONDS - t < 480)); do
        running || { say "FAIL: it stopped"; tail -5 "${log%/*}/start.log" "${log}"; exit 1; }
        timeout 25 "${vm}" ssh 'systemctl is-active wadd' 2> /dev/null | grep -qx active && { say "up after $((SECONDS - t)) s, $(grep -a -m1 -o 'wados-boot:.*' "${log}")"; return; }
        sleep 5
    done
    say "FAIL: not up after 8 minutes"; tail -20 "${log}"; exit 1
}
booted() { timeout 60 "${vm}" ssh 'bootc status --format json | python3 -c "import json,sys; print(json.load(sys.stdin)[\"status\"][\"booted\"][\"image\"][\"imageDigest\"])"' 2> /dev/null | tail -n1; }
off() { say "shutting down"; timeout 60 "${vm}" ssh "$* systemctl poweroff" > /dev/null 2>&1; down; }
running && { say "FAIL: it's running already"; exit 1; }
up; new="$(booted)"; say "running ${new:0:19}"
want="$(cat "${log%/*}/update.digest" 2> /dev/null)"
[[ -z "${want}" || "${new}" == "${want}" ]] || { say "FAIL: that isn't the update (${want:0:19}): was it switched to?"; exit 1; }
timeout 60 "${vm}" ssh 'echo "failed: $(systemctl --failed --no-legend --plain | cut -d" " -f1 | xargs)"; id -un 1000; podman images -q | wc -l; touch /var/lib/kept' 2> /dev/null
off 'bootc rollback;'
up; old="$(booted)"; say "running ${old:0:19}"
kept="$(timeout 60 "${vm}" ssh 'test -e /var/lib/kept && echo kept' 2> /dev/null | tail -n1)"
off
[[ "${new}" == sha256:* && "${old}" == sha256:* && "${new}" != "${old}" && "${kept}" == kept ]] \
    && say "ok: updated, rolled back, and kept the data" || { say "FAIL: new ${new}, old ${old}, data '${kept}'"; exit 1; }
