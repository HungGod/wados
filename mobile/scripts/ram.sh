#!/usr/bin/env bash
# The whole OS image on the phone, from RAM: it writes nothing to the phone's
# storage, and a restart brings Android back. Someone has to be at the phone.
#   ram.sh start    Android or fastboot to WadOS (person: tester, PIN 1234)
#   ram.sh small     only the small root, with adb (scripts/install.sh works from there)
#   ram.sh wadspace  gives the started system the base its wadspaces run on (build.sh wadspace-store)
#   ram.sh run …    runs a command in it, as root
#   ram.sh charge faults|watch|log  the charger, with someone at the phone (trial/charge-test)
#   ram.sh where     notes its Wi-Fi address: `run` and `charge log` go there when the cable is out
#   ram.sh log       its journal and what crashed, into private/logs
#   ram.sh vm       the same start in the virtual machine, without the phone
# The Wi-Fi in private/wifi.txt and the phone's own firmware go only to its RAM.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cache="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}"; serial="$(cat "${cache}/usb-serial")"
private="${WADOS_MOBILE_PRIVATE:-${HOME}/.local/share/wados-mobile/private}"
on() { timeout "${T:-20}" adb -s "${serial}" shell "$@" < /dev/null; }
inside() { on "/bin/busybox nsenter -t 1 -m -u -i -n -p -r -w /usr/bin/env -i PATH=/usr/bin:/usr/sbin HOME=/root TERM=dumb bash -c $(printf %q "$*")"; }
# By the cable, else by Wi-Fi: it says where it is when it starts (`ram.sh where`).
run() {
    if [[ "$(timeout 5 adb -s "${serial}" get-state 2> /dev/null)" == device ]]; then inside "$@"; return; fi
    [[ -s "${cache}/ram-address" ]] || { echo "no phone on the cable, and no address of it" >&2; return 1; }
    timeout "${T:-20}" ssh -i "${private}/ssh/phone" -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=8 \
        "tester@$(cat "${cache}/ram-address")" "echo 1234 | sudo -S -p '' bash -c $(printf %q "$*")"
}
where() {
    inside "ip -4 -o addr show scope global | sed -n 's/.*wlan[0-9]* *inet \\([0-9.]*\\).*/\\1/p' | head -n1" | tr -d '\r' > "${cache}/ram-address"
    [[ -s "${cache}/ram-address" ]] || { echo "it isn't on the Wi-Fi" >&2; return 1; }
}

# What goes in /var: the first boot's files (host/usr/libexec/wados/provision).
make_var() { # folder, with the phone's own things?
    local v="$1/var" p="$1/var/lib/wados/provision"
    mkdir -p "${p}/nm" "${v}/lib/wados-phone/firmware"; chmod 711 "${v}/lib/wados" "${v}/lib/wados-phone"; chmod 700 "${p}"
    printf 'tester\n%s\n' "$(perl -e 'print crypt("1234", "\$6\$wadosram")')" > "${p}/account"
    echo wados-phone > "${p}/hostname"
    # How many digits that has: the lock screen shows as many dots.
    echo 4 > "${v}/lib/wados-phone/pin-digits"; chmod 644 "${v}/lib/wados-phone/pin-digits"
    : > "${v}/lib/wados-phone/frames"
    if [[ "$2" == yes ]]; then
        tar -I zstd -xf "${private}/${serial}/firmware.tar.zst" -C "$1" ./usr/lib/firmware
        cp -r "$1/usr/lib/firmware/." "${v}/lib/wados-phone/firmware/"
        wifi "${p}/nm/home.nmconnection"
    fi
    # This computer's key, to reach it by Wi-Fi while the cable is out.
    local k="${private}/ssh/phone" h="$1/home/home/tester"; mkdir -p "${h}/.ssh"; chmod 700 "${h}" "${h}/.ssh"
    [[ "$2" != yes || ! -f "${k}.pub" ]] || install -m 600 "${k}.pub" "${h}/.ssh/authorized_keys"
    tar -C "${v}" --owner=0 --group=0 -cf "$1/var.tar" .; tar -C "$1/home" --owner=1000 --group=1000 -rf "$1/var.tar" home/tester
    gzip "$1/var.tar"
}

# The network in private/wifi.txt, for NetworkManager.
wifi() { # file
    local ssid psk; [[ -s "${private}/wifi.txt" ]] || return 0
    { IFS= read -r ssid; IFS= read -r psk || true; } < "${private}/wifi.txt"
    # As bytes: a name may hold what a keyfile gives a meaning to.
    printf '[connection]\nid=home\ntype=wifi\n\n[wifi]\nssid=%s\n\n[wifi-security]\nkey-mgmt=wpa-psk\npsk=%s\n' \
        "$(printf %s "${ssid}" | od -An -v -tu1 | tr -s ' \n' ';' | sed 's/^;//; s/;*$/;/')" "${psk//\\/\\\\}" > "$1"
}

# The small root, with every disk read-only.
small() {
    # There already, with nothing started from it.
    [[ "$(T=5 on 'uname -r; ls /tmp/next /tmp/n 2> /dev/null; [ -e /new ] && echo started; touch /tmp/keep' 2> /dev/null || true)" != *wados-phone ]] || {
        on 'grep -q " /ram " /proc/mounts || { mkdir -p /ram; mount -t tmpfs -o size=2g ram /ram; }; for d in /dev/sd*; do blockdev --setro $d; done'; return; }
    [[ "$(timeout 5 fastboot devices)" == *"${serial}"* ]] || timeout 20 adb -s "${serial}" reboot bootloader
    for _ in $(seq 30); do [[ "$(timeout 5 fastboot devices)" == *"${serial}"* ]] && break; sleep 1; done
    timeout 40 fastboot -s "${serial}" boot "${cache}/out/ram.img" 2>&1 | grep -v "${serial}"
    local ok=""
    for _ in $(seq 20); do
        adb kill-server 2> /dev/null || true; adb start-server > /dev/null 2>&1; sleep 2
        [[ "$(T=5 on 'uname -r; touch /tmp/keep' 2> /dev/null || true)" == *wados-phone* ]] && { ok=1; break; }
    done
    [[ -n "${ok}" ]] || { echo "no answer: what's on the screen?" >&2; exit 1; }
    on 'mkdir -p /ram; mount -t tmpfs -o size=2g ram /ram; for d in /dev/sd*; do blockdev --setro $d; done'
}

start() {
    # In this computer's RAM, never on its disk: it has the Wi-Fi password.
    local sum; t="$(mktemp -d /dev/shm/wados-ram.XXXXXX)"; trap 'rm -rf "${t:?}"' EXIT; umask 077
    make_var "${t}" yes
    small
    echo "sending the image $(date +%T)"
    timeout 120 adb -s "${serial}" push "${cache}/out/phone.erofs" "${t}/var.tar.gz" "${here}/trial/start-image" /ram/ > /dev/null
    sum="$(cat "${cache}/out/phone.erofs" "${t}/var.tar.gz" | sha256sum | cut -c1-64)"
    [[ "$(T=60 on 'cat /ram/phone.erofs /ram/var.tar.gz | sha256sum' | cut -c1-64)" == "${sum}" ]] || { echo "the copy differs" >&2; exit 1; }
    on 'free -m | sed -n 2p; cp /ram/start-image /tmp/n; chmod 755 /tmp/n; mv /tmp/n /tmp/next'
    echo "starting WadOS $(date +%T)"
}

wadspace() {
    local f="${cache}/out/wadspace-store.erofs" dev
    [[ -s "${f}" ]] || { echo "no store: build.sh wadspace-store" >&2; exit 1; }
    timeout 90 adb -s "${serial}" push "${f}" /ram/ > /dev/null
    [[ "$(T=40 on 'sha256sum /ram/wadspace-store.erofs' | cut -c1-64)" == "$(sha256sum "${f}" | cut -c1-64)" ]] || { echo "the copy differs" >&2; exit 1; }
    dev="$(on 'd=$(losetup -f); losetup -r $d /ram/wadspace-store.erofs && echo $d' | tr -d '\r')"
    [[ "${dev}" == /dev/loop* ]] || { echo "no loop device: ${dev}" >&2; exit 1; }
    # The store is an extra, read-only one of Podman's (its storage.conf names
    # the folder), and what it writes itself is in RAM. The kernel then shows the
    # image with a wadspace's owners as it's mounted; nothing is copied. Podman
    # looked before, with its storage on the image's own overlay, and noted that
    # the kernel can't: that note has to go, or it copies through fuse-overlayfs.
    T=60 run "set -e; c=/var/lib/containers; mount -t erofs -o ro ${dev} /usr/lib/containers/storage
        systemctl stop podman.socket podman.service
        mountpoint -q \$c || mount -t tmpfs -o mode=700,size=1200m store \$c
        find /run/containers/storage/overlay -maxdepth 1 -name '*-false' -delete || true
        systemctl start podman.socket; systemctl try-restart wadd; podman images"
}

charge() {
    case "$1" in
        faults | watch)
            [[ "$(run 'grep -c " /sysroot " /proc/mounts || true; uname -r')" == 0* ]] || { echo "only when it's started from RAM" >&2; exit 1; }
            timeout 20 adb -s "${serial}" push "${here}/trial/charge-test" /ram/ > /dev/null
            # In a unit of its own: it goes on, and ends by itself, without this computer.
            on 'cp /ram/charge-test /bin/busybox /proc/1/root/run/; chmod 755 /proc/1/root/run/charge-test /proc/1/root/run/busybox'
            run "systemctl reset-failed charge-test 2> /dev/null; systemd-run -q --unit=charge-test bash /run/charge-test $1 && sleep 3; systemctl is-active charge-test"
            [[ "$1" == watch ]] || { sleep 175; charge log; } ;;
        log)
            run 'journalctl -b -u charge-test --no-pager -o cat | tail -n 40; echo; tail -n 3 /var/log/charge.csv 2> /dev/null; true'
            mkdir -p "${private}/logs"; run 'cat /var/log/charge.csv 2> /dev/null || true' > "${private}/logs/charge-$(date +%Y%m%d-%H%M).csv" ;;
        stop) run 'systemctl stop charge-test' ;;
        *) echo "faults, watch, log or stop?" >&2; exit 2 ;;
    esac
}

# The Wi-Fi's name may be in it: it stays with the private things.
log() {
    local f; mkdir -p "${private}/logs"; f="${private}/logs/$(date +%Y%m%d-%H%M%S).txt"; umask 077
    T=60 run 'journalctl -b --no-pager -o short-monotonic; echo; echo == crashes; coredumpctl list --no-pager; coredumpctl info --no-pager' > "${f}" 2>&1 || true
    echo "${f}: $(wc -l < "${f}") lines, $(grep -c 'moving: ' "${f}" || true) of them how smooth it was"
}

vm() {
    local t="${cache}/out/ram-vm"; rm -rf "${t:?}"; mkdir -p "${t}/disk" "${t}/root"
    make_var "${t}/root" no
    cp --reflink=auto "${cache}/out/phone.erofs" "${t}/disk/"; mv "${t}/root/var.tar.gz" "${t}/disk/"
    cp "${here}/trial/start-image" "${t}/start-image"; cp "${cache}"/out/phone-kernel/*/vmlinuz "${cache}/ram.cpio" "${t}/"
    # In place of adb: another /init, that finds the same files on a disk.
    printf '#!/bin/sh\nexport PATH=/bin:/sbin\nmount -t proc proc /proc; mount -t sysfs sysfs /sys; mount -t devtmpfs dev /dev\nmkdir -p /ram; mount -t ext4 -o ro /dev/vda /ram\nexec /bin/sh /start-image\n' > "${t}/init"
    podman run --rm --network none --security-opt label=disable -v "${t}:/t" localhost/wados-phone-vm:44 bash -euc '
        chmod 755 /t/init /t/start-image; cd /t; printf "init\nstart-image\n" | cpio -o -H newc --quiet > more.cpio
        cat ram.cpio more.cpio > initrd; mkfs.ext4 -q -d /t/disk /t/disk.img 2G; rm -r /t/disk'
    podman run --rm --replace --name wados-phone-ram-vm --timeout 420 --network none --security-opt label=disable -v "${t}:/t" localhost/wados-phone-vm:44 \
        qemu-system-aarch64 -M virt -cpu cortex-a76 -accel tcg,thread=multi,tb-size=1024 -smp 6 -m 3584 -display none -no-reboot \
        -kernel /t/vmlinuz -initrd /t/initrd -append "console=tty0 console=ttyAMA0 loglevel=4 panic=-1 enforcing=0" \
        -drive if=virtio,format=raw,readonly=on,file=/t/disk.img -serial file:/t/console.log
}

case "${1:-}" in
    start) start ;;
    small) small ;;
    wifi) umask 077; wifi "${2:?a file}" ;;
    run) shift; run "$@" ;;
    wadspace) wadspace ;;
    log) log ;;
    where) where ;;
    charge) charge "${2:-}" ;;
    vm) vm ;;
    *) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
