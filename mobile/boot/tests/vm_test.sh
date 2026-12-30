#!/usr/bin/env bash
# The boot stage in a virtual machine, on made-up userdata: hands over to the
# newest system, and stays in the rescue when there's none or it's damaged.
# One that never came up is counted, and after three times the older one starts.
# Wants build.sh phone-kernel and boot, and localhost/wados-phone-vm:44.
set -euo pipefail
cache="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}"
t="$(mktemp -d "${cache}/boot-test.XXXXXX")"; trap 'rm -rf "${t:?}"' EXIT
cp "${cache}"/out/phone-kernel/*/vmlinuz "${t}/vmlinuz"; cp "${cache}/boot.cpio" "${t}/boot.cpio"
cp "${cache}/boot-root/bin/busybox" "${t}/busybox"
cat > "${t}/make" <<'M'
set -euo pipefail
cd /t; r=/tmp/r; mkdir -p $r/bin $r/proc; cp busybox $r/bin/
printf '#!/bin/busybox sh\n/bin/busybox mount -t proc proc /proc\necho "SECOND KERNEL: $(/bin/busybox cat /proc/cmdline)"\n/bin/busybox poweroff -f\n' > $r/init; chmod 755 $r/init
(cd $r; find . | cpio -o -H newc --quiet) > second.cpio
fs() { # disk, which entries
    d=/tmp/$1; mkdir -p $d/boot/loader.1/entries $d/boot/ostree/x; ln -s loader.1 $d/boot/loader
    cp vmlinuz second.cpio $d/boot/ostree/x/; echo dtb > $d/boot/ostree/x/dtb
    for v in $2; do
        printf 'title WadOS %s\nversion %s\noptions console=ttyAMA0 loglevel=1 wados.version=%s\nlinux /boot/ostree/x/vmlinuz\ninitrd /boot/ostree/x/second.cpio\ndevicetree /boot/ostree/x/dtb\n' $v $v $v > $d/boot/loader.1/entries/ostree-$v.conf
    done
}
disk() { mkfs.ext4 -q -d /tmp/$1 /tmp/$1.fs 200M; truncate -s 204M $1.img; sgdisk -a 2048 -n 1:2048:411647 -c 1:userdata $1.img > /dev/null
    dd if=/tmp/$1.fs of=$1.img bs=1M seek=1 conv=notrunc status=none; }
fs two "9 10"; disk two
# As ostree has them: the entry's ostree= is a link to the system's folder.
systems() { # disk, good, tries
    d=/tmp/$1; s=$d/ostree/deploy/default/var/lib/wados-phone/start; mkdir -p $s
    for v in 9 10; do
        mkdir -p $d/ostree/boot.1.1/default/sum$v; ln -s ../../../deploy/default/deploy/c$v.0 $d/ostree/boot.1.1/default/sum$v/0
        sed -i "s,^options ,&ostree=/ostree/boot.1/default/sum$v/0 ," $d/boot/loader.1/entries/ostree-$v.conf
    done
    ln -s boot.1.1 $d/ostree/boot.1; printf "$2" > $s/good; [ -z "$3" ] || echo "$3" > $s/tries
}
fs fresh "9 10"; systems fresh 'c9.0\n' ""; disk fresh
fs gaveup "9 10"; systems gaveup 'c9.0\n' "c10.0 3"; disk gaveup
fs proven "9 10"; systems proven 'c9.0\nc10.0\n' "c10.0 3"; disk proven
fs broken 3; rm /tmp/broken/boot/ostree/x/second.cpio; disk broken
truncate -s 204M empty.img; sgdisk -a 2048 -n 1:2048:411647 -c 1:userdata empty.img > /dev/null
sha256sum $(ls ./*.img | grep -v fresh) > before
M
in_vm_box() { podman run --rm --timeout 100 --network none --security-opt label=disable -v "${t}:/t" localhost/wados-phone-vm:44 "$@"; }
in_vm_box bash /t/make
run() { # what it must say
    in_vm_box qemu-system-aarch64 -M virt -cpu cortex-a76 -accel tcg,thread=multi -smp 2 -m 1024 -display none -no-reboot \
        -kernel /t/vmlinuz -initrd /t/boot.cpio -append "console=ttyAMA0 loglevel=1 panic=-1" -serial "file:/t/$1.log" \
        -drive "if=virtio,format=raw,file=/t/$1.img" &
    local pid=$! i
    for i in $(seq 1 95); do grep -aqF -- "$2" "${t}/$1.log" 2> /dev/null && break; kill -0 "${pid}" 2> /dev/null || break; sleep 1; done
    if grep -aqF -- "$2" "${t}/$1.log"; then echo "ok: $1 (${i} s)"; else echo "FAIL $1: never said '$2'"; tail -15 "${t}/$1.log"; return 1; fi
}
run two "SECOND KERNEL: console=ttyAMA0 loglevel=1 wados.version=10" & a=$!
run broken "its initramfs is missing" & b=$!
run empty "no WadOS in userdata" & c=$!
bad=0; for p in $a $b $c; do wait "${p}" || bad=1; done
run fresh "wados.version=10" & a=$!
run gaveup "wados.version=9" & b=$!
run proven "wados.version=10" & c=$!
for p in $a $b $c; do wait "${p}" || bad=1; done
in_vm_box sh -c 'cd /t && sha256sum -c --quiet before' && echo "ok: nothing written to the disks" || bad=1
[[ "$(in_vm_box sh -c 'dd if=/t/fresh.img of=/tmp/f bs=1M skip=1 status=none; debugfs -R "cat /ostree/deploy/default/var/lib/wados-phone/start/tries" /tmp/f 2> /dev/null')" == "c10.0 1" ]] \
    && echo "ok: the first try is counted" || { echo "FAIL: not counted"; bad=1; }
exit "${bad}"
