#!/usr/bin/env bash
# Tries WadOS's kernel on the phone, all in its RAM: sends the userland,
# modules and firmware to a phone already started with
# `fastboot boot ~/.cache/wados-mobile/out/trial.img`, then runs the tests.
#   mobile/scripts/trial.sh [setup] [touch] [podman] [wifi] [status]   (all unless told)
#   mobile/scripts/trial.sh charge   the charger, with someone at the phone
#   mobile/scripts/trial.sh join   onto the Wi-Fi in private/wifi.txt (name, then password)
set -euo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}"
serial="$(cat "${CACHE}/usb-serial")"
private="${WADOS_MOBILE_PRIVATE:-${HOME}/.local/share/wados-mobile/private}/${serial}"
on() { timeout "${T:-100}" adb -s "${serial}" shell "$@" < /dev/null; }
send() { zstd -dc "$1" | timeout 200 adb -s "${serial}" shell -T 'tar -x -C /trial'; }
[[ $# -gt 0 ]] || set -- setup touch podman wifi status
[[ "$(on uname -r)" == *wados-trial* ]] || { echo "trial.sh: the phone isn't running the trial image" >&2; exit 1; }
timeout 20 adb -s "${serial}" push "${HERE}/trial/on-phone.sh" /tmp/on-phone.sh > /dev/null
bad=0
for t in "$@"; do
    echo "== ${t}"
    if [[ "${t}" == join ]]; then
        # Its clock starts at 1970, and certificates need the date.
        on date -u -s "@$(date +%s)" > /dev/null
        timeout 110 adb -s "${serial}" shell -T sh /tmp/on-phone.sh join < "${private%/*}/wifi.txt" || bad=1
        continue
    fi
    on sh /tmp/on-phone.sh "${t}" || { bad=1; [[ "${t}" != setup ]] || exit 1; }
    if [[ "${t}" == setup ]]; then
        send "${CACHE}/out/trial-os.tar.zst"
        send "${CACHE}/out/trial-modules.tar.zst"
        send "${private}/firmware.tar.zst"
        timeout 60 adb -s "${serial}" push "${CACHE}/out/alpine-arm64.tar" /trial/root/alpine.tar > /dev/null
        on sh /tmp/on-phone.sh finish
    fi
done
exit "${bad}"
