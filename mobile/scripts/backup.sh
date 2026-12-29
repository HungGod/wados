#!/usr/bin/env bash
# Copies the phone's partitions off it, from the rescue image over adb. It only
# reads: the rescue image has set every disk read-only, which this checks first.
#
#   mobile/scripts/backup.sh [--serial S]     every partition except userdata
#
# Into WADOS_MOBILE_PRIVATE (~/.local/share/wados-mobile/private)/<serial>/<time>/,
# outside the repo: it holds the phone's IMEI, keys and calibration. Never
# publish it, and never write one phone's copy to another. Each partition is
# hashed on the phone twice (before and after) and here once: all three must match.
set -euo pipefail
PRIVATE="${WADOS_MOBILE_PRIVATE:-${HOME}/.local/share/wados-mobile/private}"
die() { echo "backup.sh: $*" >&2; exit 1; }
SERIAL="$(adb get-serialno 2> /dev/null || true)"
[[ "${1:-}" == --serial ]] && SERIAL="${2:?--serial takes a serial number}"
[[ "${SERIAL}" =~ ^[A-Za-z0-9]+$ ]] || die "which phone? --serial"
sh_() { adb -s "${SERIAL}" shell "$1" < /dev/null | tr -d '\r'; }

[[ "$(sh_ 'touch /tmp/keep; test -f /etc/usb-serial && echo rescue')" == rescue ]] || die "that phone isn't in the rescue image"
rw="$(sh_ 'for d in /dev/sd*; do [ "$(blockdev --getro $d)" = 1 ] || echo $d; done')"
[[ -z "${rw}" ]] || die "these disks aren't read-only: ${rw}"

umask 077
out="${PRIVATE}/${SERIAL}/$(date -u +%Y%m%dT%H%M%SZ)"; mkdir -p "${out}"
# name, node, bytes: from each partition's uevent.
sh_ 'for p in /sys/class/block/sd*/partition; do d=${p%/partition}; n=$(sed -n "s/^PARTNAME=//p" $d/uevent); echo "$n ${d##*/} $(($(cat $d/size) * 512))"; done' > "${out}/partitions.txt"
[[ -s "${out}/partitions.txt" ]] || die "the phone listed no partitions"
for need in persist modemst1 modemst2 fsg_a utags hw boot_a init_boot_a vendor_boot_a dtbo_a vbmeta_a super; do
    grep -q "^${need} " "${out}/partitions.txt" || die "no partition called ${need}: not going on"
done
sh_ 'dmesg' > "${out}/dmesg.txt"
adb -s "${SERIAL}" exec-out 'cat /sys/firmware/bootloader/fdt' > "${out}/bootloader.dtb"
adb -s "${SERIAL}" exec-out 'cat /sys/firmware/bootloader/initrd' > "${out}/bootloader-initrd.img"
# The disks' own partition tables: the first and last 24 KiB of each.
for d in a b c d e f; do
    adb -s "${SERIAL}" exec-out "dd if=/dev/sd${d} bs=4096 count=6 2>/dev/null" > "${out}/gpt-sd${d}-head.bin"
    adb -s "${SERIAL}" exec-out "s=\$((\$(cat /sys/class/block/sd${d}/size) / 8)); dd if=/dev/sd${d} bs=4096 skip=\$((s - 6)) 2>/dev/null" > "${out}/gpt-sd${d}-tail.bin"
done
bad=0
while read -r name node bytes; do
    [[ "${name}" == userdata ]] && continue
    a="$(sh_ "sha256sum /dev/${node}" | cut -d' ' -f1)"
    adb -s "${SERIAL}" exec-out "cat /dev/${node}" < /dev/null > "${out}/${name}.img"
    b="$(sha256sum "${out}/${name}.img" | cut -d' ' -f1)"
    c="$(sh_ "sha256sum /dev/${node}" | cut -d' ' -f1)"
    if [[ "${a}" == "${b}" && "${b}" == "${c}" && "$(stat -c %s "${out}/${name}.img")" == "${bytes}" ]]; then
        echo "${b}  ${name}.img" >> "${out}/SHA256SUMS"; echo "ok   ${name} (${bytes})"
    else
        echo "BAD  ${name}" >&2; bad=1
    fi
done < "${out}/partitions.txt"
[[ "${bad}" == 0 ]] || die "some partitions didn't match: this backup isn't good"
touch "${out}/COMPLETE"; echo "backup: ${out}"
