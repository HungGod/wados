#!/bin/bash
# modem-data copies once, all or nothing, and never writes what it copies.
set -euo pipefail
run="$(cd "$(dirname "$0")/.." && pwd)/usr/libexec/wados-phone/modem-data"
t="$(mktemp -d)"; trap 'rm -rf "${t}"' EXIT
mkdir "${t}/parts"
for p in modemst1 modemst2 fsc fsg_a fsg_b; do echo "data ${p}" > "${t}/parts/${p}"; done
before="$(cat "${t}"/parts/* | sha256sum)"
echo "x wados.slot=_b y" > "${t}/cmdline"
export WADOS_RMTFS="${t}/rmtfs" WADOS_PARTS="${t}/parts" WADOS_CMDLINE="${t}/cmdline"
mv "${t}/parts/fsc" "${t}/fsc"
if "${run}" 2> /dev/null; then echo "went on without a partition" >&2; exit 1; fi
[[ ! -e "${t}/rmtfs/.copied" ]]
mv "${t}/fsc" "${t}/parts/fsc"
"${run}"
[[ "$(cat "${t}/rmtfs/modem_fs1" "${t}/rmtfs/modem_fsg")" == $'data modemst1\ndata fsg_b' ]]
[[ "$(stat -c %a "${t}/rmtfs/modem_fs1")" == 600 ]]
echo changed > "${t}/rmtfs/modem_fs1"; "${run}"
[[ "$(cat "${t}/rmtfs/modem_fs1")" == changed ]]
[[ "$(cat "${t}"/parts/* | sha256sum)" == "${before}" ]]
echo "ok: modem-data"
