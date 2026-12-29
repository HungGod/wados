#!/usr/bin/env bash
# This phone's own firmware and modem data, out of its backup, as
# firmware.tar.zst for trial.sh (build.sh firmware runs this in the builder).
# /backup is the backup, read-only; /private is outside the repo. Motorola's
# files and this phone's identity: never published, never for another phone.
set -euo pipefail
umask 077
w=/tmp/fw; t="${w}/tree"; fw="${t}/usr/lib/firmware"; tools=/cache/qca-swiss-army-knife/tools/scripts/ath10k
mkdir -p "${w}/vendor" "${fw}/ath10k/WCN3990/hw1.0" "${t}/var/lib/rmtfs" "${t}/root"
debugfs -R "rdump /image ${w}" /backup/modem_a.img > /dev/null 2>&1
[[ -s "${w}/image/modem.mdt" && -s "${w}/image/wlanmdsp.mbn" ]] || { echo "no modem firmware in modem_a" >&2; exit 1; }
cp -r "${w}/image/." "${fw}/"
lpunpack -p vendor_a /backup/super.img "${w}" > /dev/null 2>&1
fsck.erofs --extract="${w}/vendor" --no-preserve --overwrite "${w}/vendor_a.img" > /dev/null
cp "${w}"/vendor/firmware/{chipone_firmware.bin,aw882xx_acf.bin} "${fw}/"

# The radio's version (RET or ATT) picks the Wi-Fi calibration.
radio="$(python3 -I - /backup/hw.img << 'P'
import struct, sys
b, at = open(sys.argv[1], "rb").read(1 << 20), 0
while at + 44 <= len(b):
    name = b[at:at + 32].split(b"\0")[0]
    size = struct.unpack(">I", b[at + 32:at + 36])[0]
    if not name:
        break
    if name == b"radio":
        print(b[at + 44:at + 44 + size].rstrip(b"\0").decode())
    at += 44 + ((size + 3) & ~3)
P
)"
case "${radio}" in RET) board=epa ;; ATT) board=ipa ;; *) echo "unknown radio '${radio}'" >&2; exit 1 ;; esac
printf %s "${radio}" > "${t}/root/radio"
cd "${fw}/ath10k/WCN3990/hw1.0"
cp "${fw}/bdwlan_fogona_${board}.bin" board.bin
echo '[{"names": ["bus=snoc,qmi-board-id=ff,qmi-chip-id=150,variant=Motorola_fogona", "bus=snoc,qmi-board-id=ff"], "data": "board.bin"}]' > board.json
python3 "${tools}/ath10k-bdencoder" --create board.json --output board-2.bin > /dev/null
rm board.bin board.json
# As pmaports builds it for this phone.
python3 "${tools}/ath10k-fwencoder" --create \
    --features=wowlan,no-nwifi-decap-4addr-padding,mfp-support,allows-mesh-bcast,mgmt-tx-by-ref,non-bmi,single-chan-info-per-channel \
    --set-wmi-op-version=tlv --set-htt-op-version=tlv --set-fw-api=5 > /dev/null
[[ -s board-2.bin && -s firmware-5.bin ]]

for p in modemst1:modem_fs1 modemst2:modem_fs2 fsc:modem_fsc fsg_a:modem_fsg; do
    cp "/backup/${p%%:*}.img" "${t}/var/lib/rmtfs/${p##*:}"
done
tar -C "${t}" --owner=0 --group=0 --mode=u=rwX,go=rX -cf - . | zstd -q -f -T0 -o /private/firmware.tar.zst
echo "radio ${radio}, Wi-Fi calibration ${board}, $(find "${t}" -type f | wc -l) files"
