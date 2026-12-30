#!/usr/bin/env bash
# An update that never comes up, on the virtual phone: it has to be tried three
# times, and then the system before it has to start by itself, data and all.
# About 45 minutes. Wants build.sh os and boot; makes out/vm anew
# (`start`: goes on with the install and update that are there).
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"; vm="${here}/scripts/vm.sh"
v="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}/out/vm"
start=/var/lib/wados-phone/start broken=localhost/wados-phone:broken
say() { echo "$(date +%T) $*"; }
bad() { say "FAIL: $*"; tail -n 25 "${v}/console.log" 2> /dev/null; exit 1; }
trap 'podman rm -f -t 1 wados-phone-vm > /dev/null 2>&1 || true' EXIT
# Podman's answer is wrong now and then, as a machine starts: no is four times no.
running() {
    local _; for _ in 1 2 3 4; do
        [[ "$(podman inspect -f '{{.State.Running}}' wados-phone-vm 2> /dev/null)" == true ]] && return; sleep 1
    done; return 1
}
in_vm() { timeout "${T:-60}" "${vm}" ssh "$@" 2> /dev/null; }
boot() { rm -f "${v}/console.log"; "${vm}" start > "${v}/start.log" 2>&1 &
    # The first time it makes the disk before.
    for _ in $(seq 100); do sleep 3; ! running || return 0; done; bad "it didn't start"
}
ends() { local t=${SECONDS}; while running; do ((SECONDS - t < $1)) || bad "it's still running after $1 s"; sleep 3; done; }
system() { in_vm 'basename "$(readlink "/sysroot$(grep -oP "(^| )ostree=\K\S+" /proc/cmdline)")"' | tail -n1; }
came_up() { # until it says so itself
    local t=${SECONDS}
    until in_vm "grep -qxF \"\$(basename \"\$(readlink \"/sysroot\$(grep -oP '(^| )ostree=\\K\\S+' /proc/cmdline)\")\")\" ${start}/good"; do
        ((SECONDS - t < 600)) || bad "not up after 10 minutes"; running || bad "it stopped"; sleep 5
    done
    say "up after $((SECONDS - t)) s: $(system)"
}

if [[ "${1:-}" != start ]]; then
    say "installing, and an update without wadd's service"
    printf 'FROM localhost/wados-phone:latest\nRUN rm /usr/lib/systemd/system/wadd.service\n' | podman build -q --platform linux/arm64 -t "${broken}" - > /dev/null
    "${vm}" install > /dev/null 2>&1 || bad "the install"
    IMAGE="${broken}" "${vm}" update
fi
boot; came_up; old="$(system)"
T=1500 in_vm "touch /var/lib/kept; mkdir -p /run/up; mount -o ro LABEL=update /run/up && bootc switch --transport oci /run/up/oci:phone > /dev/null && echo switched" | grep -qx switched || bad "bootc switch"
say "the update is in"; in_vm 'systemctl poweroff' || true; ends 200
for n in 1 2 3; do
    boot; ends 900
    grep -aqF "New system, try ${n} of 3" "${v}/console.log" || bad "try ${n} wasn't one"
    say "ok: try ${n} of 3 didn't come up, and it restarted itself"
done
boot; came_up
grep -aqF "didn't come up three times: the one before it" "${v}/console.log" || bad "the boot stage didn't go back"
[[ "$(system)" == "${old}" && "$(in_vm 'ls /var/lib/kept' | tail -n1)" == /var/lib/kept ]] || bad "another system, or its data is gone"
in_vm 'systemctl poweroff' || true; ends 200
say "ok: it went back by itself, and kept the data"
