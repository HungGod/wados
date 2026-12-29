#!/usr/bin/env bash
# Starts an image from RAM again and again, and says how each start went: for
# faults that only show sometimes. With someone at the phone: a frozen start
# needs Power held, and then `starts.sh` again (it adds to the same results).
#   mobile/scripts/starts.sh [trial|rescue] [how many, 5]
# It stops at the first start that doesn't answer. Results and each start's log
# land in ~/.cache/wados-mobile/starts/<image's hash>/.
set -euo pipefail
kind="${1:-trial}"; count="${2:-5}"
CACHE="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}"
serial="$(cat "${CACHE}/usb-serial")"; image="${CACHE}/out/${kind}.img"
dir="${CACHE}/starts/${kind}-$(sha256sum "${image}" | cut -c1-12)"; mkdir -p "${dir}"
a() { timeout "${T:-8}" adb -s "${serial}" "$@" < /dev/null; }
fresh() { timeout 5 adb kill-server || true; timeout 8 adb start-server > /dev/null 2>&1 || true; sleep 2; }
usb() { cat /sys/bus/usb/devices/*/product 2> /dev/null | grep -E 'WadOS rescue|Fastboot|XT2413V' || echo none; }
for ((i = 0; i < count; i++)); do
    n="$(printf %03d "$(($(find "${dir}" -name '*.result' | wc -l) + 1))")"
    if [[ "$(usb)" != Fastboot* ]]; then
        a get-state > /dev/null 2>&1 || fresh
        if [[ "$(usb)" == *WadOS* ]]; then
            a push "${CACHE}/out/reboot-bootloader" /tmp/reboot-bootloader > /dev/null
            a shell 'chmod 755 /tmp/reboot-bootloader; sync; /tmp/reboot-bootloader' > /dev/null 2>&1 || true
        else
            a reboot bootloader > /dev/null 2>&1 || true
        fi
        for _ in $(seq 25); do [[ "$(usb)" == Fastboot* ]] && break; sleep 1; done
    fi
    [[ "$(usb)" == Fastboot* ]] || { echo "the phone isn't in its bootloader ($(usb))" >&2; exit 1; }
    timeout 40 fastboot -s "${serial}" boot "${image}" > /dev/null 2>&1 || { echo "fastboot boot failed" >&2; exit 1; }
    for _ in $(seq 30); do [[ "$(usb)" == *WadOS* ]] && break; sleep 1; done
    if [[ "$(usb)" != *WadOS* ]]; then
        echo "no answer" | tee "${dir}/${n}.result"
        echo "start ${n}: no answer in 30 s. What's on the screen? Then hold Power." >&2; exit 1
    fi
    sleep 4; fresh
    log="${dir}/${n}.log"; a shell 'touch /tmp/keep; dmesg' > "${log}" || true
    [[ -s "${log}" ]] || { fresh; a shell dmesg > "${log}"; }
    if grep -q 'Failed to initialize panel' "${log}"; then panel=dark
    elif grep -q 'bl: settled.*0x54=0x2c.*0x0a=0x9c' "${log}"; then panel=on
    else panel=unclear; fi
    echo "panel ${panel}, retries $(grep -c 'power-cycling for attempt' "${log}" || true), PLL $(grep -c 'PLL latch failed' "${log}" || true), clock $(grep -c "didn't update its configuration" "${log}" || true), memory faults $(grep -c 'Unhandled context fault' "${log}" || true)" > "${dir}/${n}.result"
    echo "start ${n}: $(cat "${dir}/${n}.result")"
done
