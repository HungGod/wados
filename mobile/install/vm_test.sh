#!/usr/bin/env bash
# The install on the virtual phone, with the scripts the real one gets
# (scripts/install.sh vm): a disk with Android's leftovers in userdata and
# boot_a and one partition that isn't ours, the writes, and the first start.
# `start`: only the first start, of a disk that's written already.
# Wants install.sh prepare. The virtual phone answers on a port, not by adb.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"; cache="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}"
v="${cache}/out/install" name=wados-phone-install-vm box=localhost/wados-phone-vm:44
key="${WADOS_MOBILE_PRIVATE:-${HOME}/.local/share/wados-mobile/private}/ssh/phone"
export WADOS_INSTALL_VM=1
bad() { echo "FAIL $*" >&2; exit 1; }
say() { echo "$(date +%T) $*"; }
box() { podman run --rm --network none --security-opt label=disable -v "${v}:/vm" -v "${cache}:/cache:ro" "${box}" "$@"; }
stop() { podman rm -f -t 1 "${name}" > /dev/null 2>&1 || true; }
qemu() { # initrd, serial's log, more
    local i="$1" l="$2"; shift 2; stop; rm -f "${v:?}/${l}"
    podman run -d --rm --name "${name}" --security-opt label=disable -v "${v}:/vm" "${box}" \
        qemu-system-aarch64 -M virt,gic-version=3 -cpu cortex-a76 -accel tcg,thread=multi,tb-size=1024 -smp 6 -m 3584 -display none -no-reboot \
        -device virtio-rng-pci -kernel /vm/vmlinuz -initrd "/vm/${i}" -append "console=ttyAMA0 loglevel=4 panic=-1" -drive if=virtio,format=raw,file=/vm/phone.img \
        -netdev user,id=n0,hostfwd=tcp:127.0.0.1:5000-:5000,hostfwd=tcp:127.0.0.1:5001-:5001,hostfwd=tcp:127.0.0.1:2222-:22 -device virtio-net-pci,netdev=n0 \
        -serial "file:/vm/${l}" "$@" > /dev/null
}
trap stop EXIT

disk() {
    stop; rm -f "${v}/phone.img"; cp "${cache}/boot.cpio" "${cache}/ram.cpio" "${v}/"
    cat > "${v}/init" <<'I'
#!/bin/sh
export PATH=/bin:/sbin
mount -t proc proc /proc; mount -t sysfs sysfs /sys; mount -t devtmpfs dev /dev; mount -t tmpfs tmpfs /tmp
for d in /dev/vd*; do blockdev --setro "$d"; done
busybox ip link set lo up; busybox ip link set eth0 up; busybox ip addr add 10.0.2.15/24 dev eth0
printf '#!/bin/sh\nread -r f; cat > "$f"; touch "$f.ok"\n' > /tmp/take; chmod 755 /tmp/take
( while :; do nc -l -p 5001 -e /tmp/take; done ) &
echo "PHONE ready" > /dev/console
while :; do nc -l -p 5000 -e /bin/sh; done
I
    box bash -euc '
        chmod 755 /vm/init; cd /vm; echo init | cpio -o -H newc --quiet > more.cpio; cat ram.cpio more.cpio > small.cpio
        u=$(($(stat -c %s userdata.img) / 512)); b=$(($(stat -c %s boot_a.img) / 512))
        truncate -s $(((u + b + 40960) * 512)) phone.img
        sgdisk -a 2048 -n 1:2048:+4M -c 1:persist -n 2:10240:$((10240 + b - 1)) -c 2:boot_a phone.img > /dev/null
        s=$(sgdisk -F phone.img); sgdisk -a 2048 -n 3:$s:$((s + u - 1)) -c 3:userdata phone.img > /dev/null
        sgdisk -p phone.img | tail -n 3
        # What Android left, all over the first 3 GiB and at places after it.
        dd if=/dev/urandom of=/tmp/r bs=1M count=64 status=none
        for i in $(seq 0 47); do dd if=/tmp/r of=phone.img bs=1M seek=$((1 + i * 64)) conv=notrunc status=none; done
        for i in $(seq 4 48); do dd if=/tmp/r of=phone.img bs=1M seek=$((i * 1024)) conv=notrunc status=none; done
        sgdisk -v phone.img | tail -n 1
        dd if=phone.img bs=512 skip=2048 count=8192 status=none | sha256sum > persist.sum'
}
install() {
    disk
    say "the installer, on the virtual phone"
    qemu small.cpio install-console.log
    for _ in $(seq 60); do grep -aq "PHONE ready" "${v}/install-console.log" 2> /dev/null && break; sleep 1; done
    "${here}/scripts/install.sh" check
    "${here}/scripts/install.sh" boot_a write
    "${here}/scripts/install.sh" userdata write
    stop; sleep 1
    box bash -euc 'cd /vm; dd if=phone.img bs=512 skip=2048 count=8192 status=none | sha256sum -c persist.sum > /dev/null' || bad "it wrote to a partition that isn't its own"
    say "ok: written, and nothing else was"
}
[[ "${1:-}" == start ]] || install

say "its first start, through the boot stage"
in_vm() { timeout "${T:-40}" podman exec -i "${name}" ssh -i /tmp/key -p 2222 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=8 me@127.0.0.1 "$@"; }
qemu boot.cpio console.log
podman exec -i "${name}" sh -c 'umask 077; cat > /tmp/key' < "${key}"
t=${SECONDS}
until [[ "$(T=20 in_vm 'systemctl is-active wadd' 2> /dev/null)" == active ]]; do
    ((SECONDS - t < 420)) || { tail -n 30 "${v}/console.log"; bad "not up after 7 minutes"; }; sleep 3
done
say "up after $((SECONDS - t)) s"
in_vm 'echo "who: $(id -un) $(id -u)"; ls -A /var/lib/wados-phone; stat -c "%U %a %n" /var/lib/wados-phone/setup /var/lib/wados-phone/setup/key; getenforce; df -h /sysroot | tail -n1'
# Root's part, with the password that's there until there's a PIN.
T=900 in_vm 'sudo -S -p "" bash -s < <(cat /var/lib/wados-phone/setup/key; cat <<"R"
set -u; no() { echo "FAIL $*"; }
f="$(systemctl --failed --no-legend --plain | cut -d" " -f1 | grep -vx wados-phone-usb.service | xargs)" # no USB socket here
[ -z "$f" ] || no "failed: $f"
echo "denied: $(journalctl -b --no-pager | grep -c "avc:  denied")"
ls -Z /var/lib/wados-phone/firmware | head -n 2
[ -z "$(find /var/lib/wados /var/home -context "*unlabeled*" 2> /dev/null | head -n1)" ] || no "files without a label"
for i in $(seq 100); do [ -e /var/lib/wados-phone/base ] || break; sleep 3; done
podman images --format "{{.Repository}}:{{.Tag}}"; [ ! -e /var/lib/wados-phone/base ] || no "the base is not loaded"
for i in $(seq 40); do [ -s /var/lib/wados-phone/start/good ] && break; sleep 2; done
echo "good: $(cat /var/lib/wados-phone/start/good)"
printf "Test phone\n" > /var/lib/wados-phone/setup/name; touch /var/lib/wados-phone/setup/done; sleep 6
echo "named: $(hostnamectl hostname), $(hostnamectl hostname --pretty)"; cat /etc/wados/wadd.toml; [ ! -e /var/lib/wados-phone/setup ] || no "the setup is not over"
R
)' | tee "${v}/first-start.log"
grep -q '^FAIL' "${v}/first-start.log" && exit 1
grep -q '^named: test-phone' "${v}/first-start.log" && say "ok: installed, started, and set up"
