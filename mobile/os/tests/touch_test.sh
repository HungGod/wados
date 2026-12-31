#!/bin/bash
# os/usr/libexec/wados-phone/touch-start, off the phone.
set -euo pipefail
b="$(cd "$(dirname "$0")/.." && pwd)/usr/libexec/wados-phone"; t="$(mktemp -d)"; trap 'rm -rf "${t:?}"' EXIT
bad() { echo "FAIL $*" >&2; exit 1; }
mkdir -p "${t}"/{bin,sys/class/input/input3,sys/class/graphics/fb0,sys/bus/spi/drivers/chipone_icnl9916_spi,sys/bus/spi/devices/spi0.0}
printf '#!/bin/bash\nexit 0\n' > "${t}/bin/sleep"; chmod 755 "${t}/bin/sleep"
s="${t}/sys"; bind="${s}/bus/spi/drivers/chipone_icnl9916_spi/bind"; name="${s}/class/input/input3/name"
echo gpio-keys > "${name}"; echo of:NtouchscreenT-Cchipone,icnl9916 > "${s}/bus/spi/devices/spi0.0/modalias"; touch "${s}/class/graphics/fb0/blank"
go() { PATH="${t}/bin:${PATH}" WADOS_SYS="${s}" "${b}/touch-start" > /dev/null 2>&1; }
go && bad "no touchscreen, and it's content"
[[ "$(cat "${bind}")" == spi0.0 ]] || bad "the driver wasn't asked again"
rm "${bind}"; echo "ChipOne ICNL9916 Touchscreen" > "${name}"; go || bad "it's there"
[[ ! -e "${bind}" && "$(cat "${s}/class/graphics/fb0/blank")" == 0 ]] || bad "asked again, or the screen stays off"
echo "ok: the touchscreen starts"
