#!/usr/bin/env bash
# The phone's image in a virtual arm64 machine on this computer. It has no
# screen, modem or touch of the phone's: it's for the install, the start and wadd.
#
#   mobile/scripts/vm.sh install   out/vm/userdata.img: the image, installed (test account)
#   mobile/scripts/vm.sh again     the same, from what `install` copied last
#   mobile/scripts/vm.sh start     starts it through the boot stage; its console is out/vm/console.log
#   mobile/scripts/vm.sh update    puts IMAGE on a disk for the next start: in it,
#                                  mount it and `bootc switch --transport oci /run/up/oci:phone`
#                                  (elsewhere than the last one: from the same path bootc sees no change)
#   mobile/scripts/vm.sh ssh …     runs a command in it, as root
#   mobile/scripts/vm.sh stop
#
# Env: IMAGE (localhost/wados-phone:latest), SIZE of the filesystem (8G; for the
# phone, exactly its userdata's: nothing grows it), CPUS (6), MEM (3584 MB, about the phone's),
# VM_DIR (out/vm), BARE=1: nobody's account in it (scripts/install.sh).
set -euo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="${WADOS_MOBILE_CACHE:-${HOME}/.cache/wados-mobile}"
IMAGE="${IMAGE:-localhost/wados-phone:latest}" SIZE="${SIZE:-8G}" CPUS="${CPUS:-6}" MEM="${MEM:-3584}"
VM="${VM_DIR:-${CACHE}/out/vm}" BUILDER=localhost/wados-phone-vm:44
die() { echo "vm.sh: $*" >&2; exit 1; }
machine() { # name, then qemu's arguments
    local name="$1"; shift
    podman run --rm --replace --name "${name}" --security-opt label=disable -v "${VM}:/vm" -v "${HERE}:/mobile:ro" "${BUILDER}" \
        qemu-system-aarch64 -M virt,gic-version=3 -cpu cortex-a76 -accel tcg,thread=multi,tb-size=1024 \
        -smp "${CPUS}" -m "${MEM}" -display none -no-reboot -device virtio-rng-pci "$@"
}

install_image() {
    podman image exists "${BUILDER}" || podman build -q --platform linux/amd64 -t "${BUILDER}" "${HERE}/vm" > /dev/null
    [[ "$(podman image inspect --format '{{.Architecture}}' "${IMAGE}")" == arm64 ]] || die "${IMAGE} isn't an arm64 image"
    rm -rf "${VM:?}"; mkdir -p "${VM}/files"
    [[ -n "${BARE:-}" ]] && tar -cf "${VM}/provision.tar" -T /dev/null || test_person
    echo "${TARGET:-ghcr.io/hunggod/wados-phone:latest}" > "${VM}/files/target-imgref"
    skopeo copy -q "containers-storage:${IMAGE}" "oci:${VM}/files/oci:phone"
    installer_disk
    rm -rf "${VM}/files"
    run_install
}

# A test person (password 1234) with a key, in this machine only.
test_person() {
    local v="${VM}/var" h="${VM}/home"; mkdir -p "${v}/lib/wados/provision" "${h}/home/tester/.ssh"
    chmod 700 "${h}/home/tester" "${h}/home/tester/.ssh" "${v}/lib/wados/provision"; chmod 711 "${v}/lib/wados"
    ssh-keygen -q -t ed25519 -N '' -C wados-vm -f "${VM}/key"
    install -m 600 "${VM}/key.pub" "${h}/home/tester/.ssh/authorized_keys"
    printf 'tester\n%s\n' "$(perl -e 'print crypt("1234", "\$6\$wadosvm")')" > "${v}/lib/wados/provision/account"
    echo wados-vm > "${v}/lib/wados/provision/hostname"
    tar -C "${v}" --owner=0 --group=0 -cf "${VM}/provision.tar" .
    tar -C "${h}" --owner=1000 --group=1000 -rf "${VM}/provision.tar" home/tester
}

installer_disk() {
    # The installing machine's root is the image itself.
    podman unshare bash -euo pipefail -c '
        m="$(podman image mount "$1")"; trap "podman image unmount $1 > /dev/null" EXIT
        cp "${m}"/usr/lib/modules/*/vmlinuz "${m}"/usr/lib/modules/*/initramfs.img "$2/"
        podman run --rm --network none --security-opt label=disable -v "${m}:/image:ro" -v "$2:/vm" -v "$3/vm:/src:ro" "$4" bash -euc "
            mkfs.ext4 -q -F -b 4096 -m 0 -d /image /vm/installer.img 12G
            printf \"write /src/install install\nset_inode_field install mode 0100755\n\" | debugfs -w -f - /vm/installer.img > /dev/null 2>&1
            debugfs -R \"stat install\" /vm/installer.img 2> /dev/null | grep -q \"Mode:  0755\"
            mkfs.ext4 -q -F -b 4096 -m 0 -d /vm/files /vm/files.img 6G"' _ "${IMAGE}" "${VM}" "${HERE}" "${BUILDER}"
}

run_install() {
    [[ -f "${VM}/installer.img" ]] || die "nothing to install from: vm.sh install"
    rm -f "${VM}/disk.img" "${VM}/userdata.img"; truncate -s "${SIZE}" "${VM}/userdata.img"
    # The installing machine's root has no SELinux labels, so it only watches.
    machine wados-phone-vm-install -kernel /vm/vmlinuz \
        -append "root=/dev/vda rw init=/install enforcing=0 console=ttyAMA0 loglevel=4 panic=-1" \
        $(disk installer.img) $(disk userdata.img) $(disk provision.tar) $(disk files.img) \
        -serial stdio | tee "${VM}/install.log"
    grep -q '^INSTALL ok' "${VM}/install.log" || die "the install failed: ${VM}/install.log"
}
disk() { echo "-drive if=virtio,format=raw,file=/vm/$1"; }

# As the phone starts: the boot stage's own small root (with the phone's
# kernel, since its own has the phone's device tree inside), which finds
# userdata in a partition table and hands over with kexec.
start() {
    [[ -f "${VM}/userdata.img" ]] || die "nothing installed: vm.sh install"
    [[ -f "${CACHE}/boot.cpio" ]] || die "no boot stage: build.sh boot"
    cp "${CACHE}/boot.cpio" "${VM}/boot.cpio"
    if [[ ! -f "${VM}/disk.img" ]]; then
        podman run --rm --network none --security-opt label=disable -v "${VM}:/vm" "${BUILDER}" bash -euc '
            s=$(stat -c %s /vm/userdata.img); truncate -s $((s + 4194304)) /vm/disk.img
            sgdisk -a 2048 -n "1:2048:$((2047 + s / 512))" -c 1:userdata /vm/disk.img > /dev/null
            dd if=/vm/userdata.img of=/vm/disk.img bs=1M seek=1 conv=notrunc,sparse status=none'
    fi
    local more=(); [[ ! -f "${VM}/update.img" ]] || more=($(disk update.img))
    machine wados-phone-vm "${more[@]}" -kernel /vm/vmlinuz -initrd /vm/boot.cpio \
        -append "console=ttyAMA0 loglevel=4 panic=-1 ${APPEND:-}" $(disk disk.img) \
        -netdev user,id=n0,hostfwd=tcp:127.0.0.1:2222-:22 -device virtio-net-pci,netdev=n0 -serial file:/vm/console.log -monitor unix:/vm/monitor,server,nowait
}

update() {
    rm -rf "${VM:?}/up" "${VM}/update.img"; mkdir "${VM}/up"
    skopeo copy -q "containers-storage:${IMAGE}" "oci:${VM}/up/oci:phone"
    # What vm/update_test.sh expects to run.
    python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["manifests"][0]["digest"])' "${VM}/up/oci/index.json" > "${VM}/update.digest"
    podman run --rm --network none --security-opt label=disable -v "${VM}:/vm" "${BUILDER}" \
        mkfs.ext4 -q -F -b 4096 -m 0 -L update -d /vm/up /vm/update.img 6G
    rm -rf "${VM:?}/up"
}

in_vm() {
    [[ "$(podman inspect -f '{{.State.Running}}' wados-phone-vm 2> /dev/null)" == true ]] || die "it isn't running"
    podman exec -i wados-phone-vm bash -c 'cp /vm/key /tmp/key; chmod 600 /tmp/key' || die "it isn't running"
    podman exec -i wados-phone-vm ssh -i /tmp/key -p 2222 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
        -o LogLevel=ERROR -o ConnectTimeout=10 tester@127.0.0.1 "echo 1234 | sudo -S -p '' bash -c $(printf %q "$*")"
}

case "${1:-}" in
    install) install_image ;;
    again) run_install ;;
    start) start ;;
    update) update ;;
    ssh) shift; in_vm "$@" ;;
    stop) podman rm -f -t 2 wados-phone-vm ;;
    *) sed -n "2,16p" "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
