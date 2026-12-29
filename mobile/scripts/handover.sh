#!/usr/bin/env bash
# On the phone, from RAM: the boot stage, its handover (kexec) to the
# installed system's kernel, the volume keys and the watchdog. It writes
# nothing to the phone's storage. Someone has to be at the phone.
#   handover.sh start     Android or fastboot to the boot stage
#   handover.sh keys      20 s of which volume keys are held
#   handover.sh go        hands over to the image's kernel, with the rescue's root
#   handover.sh watchdog  starts the watchdog there and stops feeding it
set -euo pipefail
cache="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}"; serial="$(cat "${cache}/usb-serial")"
logs="${cache}/handover"; mkdir -p "${logs}"
on() { timeout "${T:-20}" adb -s "${serial}" shell "$@" < /dev/null; }
fresh() { adb kill-server 2> /dev/null || true; adb start-server > /dev/null 2>&1; }
answers() { # seconds: until adb answers from one of our images
    local t=${SECONDS}
    while ((SECONDS - t < $1)); do
        fresh; sleep 2
        [[ "$(T=5 on uname -r 2> /dev/null || true)" == *wados* ]] && { on 'touch /tmp/keep'; echo "answers after $((SECONDS - t)) s: $(on uname -r)"; return 0; }
    done
    echo "no answer in $1 s" >&2; return 1
}
readonly_check() { on 'for d in /dev/sd*; do [ "$(blockdev --getro $d)" = 1 ] || echo "WRITABLE $d"; done; grep -E "^/dev/(sd|dm)" /proc/mounts; echo "disks checked"'; }

case "${1:-}" in
    start)
        [[ "$(timeout 5 fastboot devices)" == *"${serial}"* ]] || timeout 20 adb -s "${serial}" reboot bootloader
        for _ in $(seq 30); do [[ "$(timeout 5 fastboot devices)" == *"${serial}"* ]] && break; sleep 1; done
        timeout 40 fastboot -s "${serial}" boot "${cache}/out/boot.img" 2>&1 | grep -v "${serial}"
        answers 45; on 'cat /tmp/rescue.log'; readonly_check ;;
    keys) T=60 on 'i=0; last=x; while [ $i -lt 100 ]; do k=$(keys | xargs); [ "$k" = "$last" ] || { echo "held: ${k:-none}"; echo "held: ${k:-none}" > /dev/tty0; last=$k; }; i=$((i + 1)); sleep 0.2; done' ;;
    go)
        k="$(echo "${cache}"/out/phone-kernel/*)"
        timeout 60 adb -s "${serial}" push "${k}/vmlinuz" "${k}/devicetree" "${cache}/rescue.cpio" /tmp/ > /dev/null
        sum="$(cat "${k}/vmlinuz" "${k}/devicetree" "${cache}/rescue.cpio" | sha256sum | cut -c1-64)"
        [[ "$(on 'cat /tmp/vmlinuz /tmp/devicetree /tmp/rescue.cpio | sha256sum | cut -c1-64' | tr -d '\r')" == "${sum}" ]] || { echo "the copy differs" >&2; exit 1; }
        on dmesg > "${logs}/stage.dmesg"
        T=40 on 'kexec -c -i -l /tmp/vmlinuz --initrd=/tmp/rescue.cpio --dtb=/tmp/devicetree --command-line="console=tty0 loglevel=4 fbcon=map:0,font:6x10 panic=10 wados.slot=_a clk_ignore_unused pd_ignore_unused regulator_ignore_unused"; echo "loaded $(cat /sys/kernel/kexec_loaded)"; cat /tmp/rescue.log | tail -3'
        echo "handing over $(date +%T)"
        T=10 on '(sleep 1; sync; kexec -e) > /dev/null 2>&1 &' || true
        sleep 4; answers 60
        on dmesg > "${logs}/phone.dmesg"; readonly_check
        model="$(on 'cat /proc/device-tree/model' | tr -d '\0\r')"
        [[ "${model}" == "Motorola Moto G Play (2024)" ]] || { echo "FAIL: the wrong device tree: ${model}" >&2; exit 1; }
        on 'echo "up $(cut -d" " -f1 /proc/uptime) s"; cat /proc/cmdline; cat /proc/device-tree/model; echo; nproc; free -m | sed -n 2p; cat /sys/class/drm/card*-DSI-1/status; ls /dev/watchdog*; cat /sys/class/watchdog/watchdog0/timeout /sys/class/watchdog/watchdog0/state' ;;
    watchdog)
        on 'cat /sys/class/watchdog/watchdog0/identity /sys/class/watchdog/watchdog0/timeout'
        echo "started, never fed: $(date +%T)"
        T=6 on '(exec 3> /dev/watchdog; echo > /proc/self/fd/3; exec sleep 600) > /dev/null 2>&1 & sleep 1; cat /sys/class/watchdog/watchdog0/state' || true
        t=${SECONDS}
        while ((SECONDS - t < 90)); do
            [[ "$(T=4 on uname -r 2> /dev/null || true)" == *wados* ]] || { echo "the phone went away after $((SECONDS - t)) s"; exit 0; }
            sleep 2
        done
        echo "still running after 90 s: the watchdog doesn't work" >&2; exit 1 ;;
    *) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
