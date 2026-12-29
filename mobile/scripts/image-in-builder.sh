#!/usr/bin/env bash
# The rescue or trial image, or the installed system's kernel, inside the
# builder (build.sh runs this).
#   image-in-builder.sh rescue|boot|trial|ram|phone
# rescue, boot and trial have the same small root. boot is the rescue, which first
# tries to start the installed system (boot/start). The trial has the full kernel,
# whose modules go to out/trial-modules.tar.zst for trial.sh to copy into the
# phone's RAM. ram is the installed system's kernel with the small root, to
# start the OS image from RAM. phone is no image: out/phone-kernel is /usr/lib/modules for
# os/Containerfile, with the kernel and its device tree in it.
set -euo pipefail
kind="${1:?rescue, boot, trial, ram or phone?}"
case "${kind}" in
    rescue | boot) base=linuxboot-fogona/config-linuxboot-fogona.aarch64; fragments=(rescue.config)
        charger='# CONFIG_CHARGER_BQ25890 is not set' ;;
    trial) base=linux-motorola-fogona/config-motorola-fogona.aarch64; fragments=(container.config trial.config)
        charger=CONFIG_CHARGER_BQ25890=m ;;  # never built in: only trial.sh charge loads it
    ram) base=linux-motorola-fogona/config-motorola-fogona.aarch64; fragments=(container.config phone.config ram.config)
        charger=CONFIG_CHARGER_BQ25890=m ;;
    phone) base=linux-motorola-fogona/config-motorola-fogona.aarch64; fragments=(container.config phone.config)
        charger=CONFIG_CHARGER_BQ25890=m ;;
    *) echo "no image ${kind}" >&2; exit 2 ;;
esac
dtb="sm6225-motorola-fogona-${kind}"; build="${kind}"
if [[ "${kind}" == boot ]]; then dtb=sm6225-motorola-fogona-rescue; build=rescue; fi
version="${build}"; [[ "${kind}" == ram ]] && version=phone   # the image's modules
out=/cache/out; obj="/cache/obj-${build}"; root="/cache/${kind}-root"; src=/cache/linux
mkdir -p "${obj}" "${out}"

small_root() {
rm -rf "${root}"; mkdir -p "${root}"

# The root: busybox, Debian's adbd and its libraries. Unpacked, never run here.
mkdir -p "${root}"/{bin,sbin,etc,proc,sys,dev,tmp,run,root,usr/bin,usr/sbin,usr/lib}
ln -s usr/lib "${root}/lib"
rm -rf /tmp/debs; mkdir /tmp/debs
while read -r _ url _; do dpkg-deb -x "/cache/debs/${url##*/}" /tmp/debs; done < /mobile/rescue/debs.lock
cp -a /tmp/debs/usr/lib/aarch64-linux-gnu "${root}/usr/lib/"
rm -rf "${root}/usr/lib/aarch64-linux-gnu"/{gconv,perl-base,audit}
cp -L /tmp/debs/usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1 "${root}/usr/lib/"
adbd="$(find /tmp/debs/usr/lib/android-sdk -name adbd -type f)"
install -m 755 "${adbd}" "${root}/usr/sbin/adbd"; ln -s ../usr/sbin/adbd "${root}/sbin/adbd"
install -m 755 /tmp/debs/usr/bin/busybox "${root}/bin/busybox"
for b in "${root}/bin/busybox" "${root}/usr/sbin/adbd"; do
    aarch64-linux-gnu-readelf -h "${b}" | grep -q 'Machine:.*AArch64' || { echo "${b} isn't an arm64 program" >&2; exit 1; }
done
if aarch64-linux-gnu-readelf -d "${root}/bin/busybox" | grep -q NEEDED; then echo "busybox isn't static" >&2; exit 1; fi
for a in $(echo sh ash cat ls mkdir mount umount echo ln sleep head tail \
        tee blockdev sync reboot dd sha256sum gzip zcat grep sed awk cut tr sort find stat du df dmesg ps kill touch \
        rm cp mv chmod env id uname readlink basename dirname xargs wc hexdump od strings test printf true false \
        sysctl i2cdetect i2cget devmem mknod date free top vi less expr seq dirname nc tar cmp md5sum); do
    [[ "${a}" == busybox ]] || ln -sf busybox "${root}/bin/${a}"
done
echo 'root:x:0:0:root:/root:/bin/sh' > "${root}/etc/passwd"
echo 'root:x:0:' > "${root}/etc/group"
install -m 600 /cache/usb-serial "${root}/etc/usb-serial"
install -m 755 /mobile/rescue/init "${root}/init"
sh -n "${root}/init"
if [[ "${kind}" == boot ]]; then
    sh -n /mobile/boot/start
    install -m 755 /mobile/boot/start "${root}/boot-start"
    install -m 755 /cache/out/kexec /cache/out/keys "${root}/bin/"
    aarch64-linux-gnu-readelf -h "${root}/bin/kexec" | grep -q 'Machine:.*AArch64'
fi
# Every library adbd's tree asks for is there.
missing=0
while read -r lib; do
    find "${root}/usr/lib" -name "${lib}" | grep -q . || { echo "missing ${lib}" >&2; missing=1; }
done < <(find "${root}/usr/sbin/adbd" "${root}/usr/lib" -type f -exec aarch64-linux-gnu-readelf -d {} + 2> /dev/null \
         | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort -u)
[[ "${missing}" == 0 ]]
(cd "${root}" && find . | LC_ALL=C sort | cpio -o -H newc -R 0:0 --quiet) > /cache/${kind}.cpio
}
[[ "${kind}" == phone ]] || small_root

# The kernel, with our patches, and that and our device tree inside it.
for p in /mobile/kernel/patches/*.patch; do
    git -C "${src}" apply --reverse --check "${p}" 2> /dev/null || git -C "${src}" apply "${p}"
done
dts="${src}/arch/arm64/boot/dts/qcom"
for f in /mobile/kernel/sm6225-motorola-fogona-*.dts; do
    cmp -s "${f}" "${dts}/${f##*/}" || cp "${f}" "${dts}/"
done
grep -q "${dtb}" "${dts}/Makefile" \
    || printf 'dtb-$(CONFIG_ARCH_QCOM)\t+= %s.dtb\n' "${dtb}" >> "${dts}/Makefile"
cd "${src}"
make_k() { nice make -s O="${obj}" ARCH=arm64 CROSS_COMPILE=aarch64-linux-gnu- LOCALVERSION="-wados-${version}" "$@"; }
cp "/cache/pmaports/device/testing/${base}" "${obj}/.config"
for f in "${fragments[@]}"; do cat "/mobile/kernel/${f}" >> "${obj}/.config"; done
wants=(CONFIG_USB_DWC3_QCOM=y CONFIG_SCSI_UFS_QCOM=y CONFIG_BLK_DEV_SD=y CONFIG_LOG_BUF_SHIFT=20 "${charger}")
if [[ "${kind}" != phone ]]; then
    echo "CONFIG_INITRAMFS_SOURCE=\"/cache/${kind}.cpio\"" >> "${obj}/.config"
    wants+=(CONFIG_BUILTIN_DTB=y "CONFIG_BUILTIN_DTB_NAME=\"qcom/${dtb}\"" "CONFIG_INITRAMFS_SOURCE=\"/cache/${kind}.cpio\""
        CONFIG_USB_CONFIGFS_F_FS=y)
fi
make_k olddefconfig
for want in "${wants[@]}"; do
    grep -qxF -- "${want}" "${obj}/.config" || { echo ".config lacks ${want}" >&2; exit 1; }
done
[[ "${build}" == rescue ]] || bash /mobile/scripts/check-config.sh "${obj}/.config"
[[ "${kind}" != phone ]] || bash /mobile/scripts/check-config.sh "${obj}/.config" /mobile/kernel/phone.config
make_k "qcom/${dtb}.dtb"
[[ "${DTB_ONLY:-0}" == 1 ]] && exit 0
targets=(Image); [[ "${build}" == rescue || "${kind}" == ram ]] || targets+=(modules)
make_k -j"${JOBS:-6}" "${targets[@]}"
if [[ "${build}" != rescue && "${kind}" != ram ]]; then
    mods="/cache/${kind}-modules"; rm -rf "${mods}"
    make_k INSTALL_MOD_PATH="${mods}" INSTALL_MOD_STRIP=1 modules_install
    find "${mods}" -type l -name build -delete
    tar -C "${mods}" --owner=0 --group=0 -cf - lib | zstd -q -f -T0 -o "${out}/${kind}-modules.tar.zst"
fi

image="${obj}/arch/arm64/boot/Image"
if [[ "${kind}" == phone ]]; then
    # As ostree wants them: vmlinuz, and devicetree for the boot entry.
    kver="$(make_k kernelrelease)"
    rm -rf "${out}/phone-kernel"; mkdir -p "${out}/phone-kernel"
    cp -a "${mods}/lib/modules/${kver}" "${out}/phone-kernel/"
    install -m 644 "${image}" "${out}/phone-kernel/${kver}/vmlinuz"
    install -m 644 "${obj}/arch/arm64/boot/dts/qcom/${dtb}.dtb" "${out}/phone-kernel/${kver}/devicetree"
    install -m 644 "${obj}/.config" "${out}/phone-kernel/${kver}/config"
    echo "kernel ${kver}"
    exit 0
fi
# This bootloader refuses an arm64 header whose text_offset isn't 0.
[[ "$(od -An -tx8 -j8 -N8 "${image}" | tr -d ' ')" == 0000000000000000 ]] || { echo "text_offset isn't 0" >&2; exit 1; }
mkbootimg --header_version 4 --kernel "${image}" --output "${out}/${kind}.img"
sha256sum "${out}/${kind}.img" | tee "${out}/${kind}.img.sha256"
