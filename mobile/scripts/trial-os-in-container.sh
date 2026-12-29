#!/usr/bin/env bash
# The trial's userland, inside a Fedora container (build.sh trial-os runs this):
# arm64 Fedora with Podman and the modem's services. No arm64 program runs
# here, so package scripts are skipped.
set -euo pipefail
r=/r
mkdir -p "${r}"/usr/{bin,lib,lib64,sbin}
for l in bin lib lib64; do ln -s "usr/${l}" "${r}/${l}"; done
rmdir "${r}/usr/sbin"; ln -s bin "${r}/usr/sbin"; ln -s usr/bin "${r}/sbin"
dnf -y --forcearch=aarch64 --installroot="${r}" --use-host-config --releasever=44 \
    --setopt=install_weak_deps=False --setopt=tsflags=noscripts,nodocs install \
    fedora-release-container bash coreutils-single util-linux kmod procps-ng \
    podman crun netavark aardvark-dns nftables iptables-nft passt \
    rmtfs tqftpserv qrtr wireless-regdb iw wpa_supplicant dhcpcd iproute iputils \
    evtest alsa-utils curl ca-certificates python3 > /tmp/dnf.log 2>&1 \
    || { grep -E '>>>|rror|ailed' /tmp/dnf.log >&2; exit 1; }
rpm --root "${r}" -q podman crun netavark rmtfs tqftpserv qrtr wireless-regdb
rm -rf "${r}"/var/cache/* "${r}/usr/share/locale"
# Package scripts would have made these.
grep -q '^root:' "${r}/etc/passwd" 2> /dev/null || echo 'root:x:0:0:root:/root:/bin/bash' > "${r}/etc/passwd"
grep -q '^root:' "${r}/etc/group" 2> /dev/null || echo 'root:x:0:' > "${r}/etc/group"
# The same list of certificates, from this container's own ca-certificates.
cp -a /etc/pki/ca-trust/extracted/. "${r}/etc/pki/ca-trust/extracted/"
[[ -s "${r}/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem" ]] || { echo "no CA bundle" >&2; exit 1; }
dnf -y -q install zstd > /dev/null
zstd --version > /dev/null
tar -C "${r}" --numeric-owner --xattrs -cf - . | zstd -q -f -T2 -o /cache/out/trial-os.tar.zst
