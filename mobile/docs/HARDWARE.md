# Hardware map: Moto G Play 2024 (fogona, XT2413V)

"Stock" is what the phone itself reported over adb (2026-12-24, build U1TF34.100-35-14, kernel 5.15.167, board revision 0xC000). "Tree" is W-Floyd's `fogona-mainline`, read as source. "Tested" is on our phone, under mainline, on the date given.

| Part | Stock | Tree | Work | Tested |
|---|---|---|---|---|
| SoC | SM6225 (khaje), 8 cores, 4 GB RAM | `sm6225.dtsi` (not upstream) | None | 2026-12-24: 8 cores, 3584 MB |
| Storage | UFS 64 GB, `4804000.ufshc`, 4096-byte sectors | Yes | Verify | 2026-12-24: reads 8 GB, no errors; writes not tried |
| Display | 720x1600, 60/90 Hz, DSI | Chipone ICNL9916C, Tianma module | Keep counting starts, see [TASKS](TASKS.md) | 2026-12-24: 10 of 10 starts with `patches/0002`, in the logs and seen by a person (3 of 4 had trouble before it) |
| Touch | Chipone (gesture sensor's vendor); Novatek and Ilitek modules are loaded too | Chipone, needs firmware from the phone | None | 2026-12-24: swipe, two fingers, aligned with the display |
| GPU | Adreno 610 | Yes | Verify | No |
| Wi-Fi, Bluetooth | `icnss2`, `btpower` | WCN3988 over ath10k | Bluetooth | 2026-12-24: Wi-Fi scans, joins at 5 GHz, HTTPS (RET radio, `epa` calibration). Bluetooth no |
| Fuel gauge | CW2217 (1-0064) | Yes, Sunwoda pack's profile | None: ours is the Sunwoda pack (SB18D96854) | 2026-12-24: level and temperature read |
| Charger | bq2589x driver (0-006a) | SC89890H, 4.40 V, 3 A | Full charge, fast chargers, [SAFETY](SAFETY.md) | 2026-12-24: follows the battery's temperature, one-minute test |
| USB-C controller | **AW35616 (0-0060)** | SGM7220 (0x47), which our phone doesn't bind | Extend `wusb3801` | No |
| USB host | Stock supports it | Device only | Needs the USB-C driver and VBUS boost | No |
| Speakers, earpiece | 2x AW882xx (1-0034, 1-0035) | AW88261 | Verify | No |
| Mics, headphones | WCD937x | WCD9370, partly experimental | Verify | No |
| Rear camera | S5KJNS (tuning files name two modules) | S5KJNS, focus, flash | Verify | No |
| Front camera | 3280x2464 array: probably S5K4H7, not OV08F10 | OV08F10 only | Confirm, then a driver | No |
| Accelerometer | Bosch bma2x2 (DSP) | Through the DSP | Services | No |
| Compass | Memsic mmc56x3x (DSP) | Through the DSP | Services | No |
| Light, proximity | Sensortek stk3a5x (DSP) | Through the DSP | Services | No |
| Barometer | Bosch bmp5 (DSP) | Through the DSP | Services | No |
| Gyroscope | None listed by Android | n/a | None | n/a |
| Modem, SMS, GPS | Qualcomm MSS | Boots; IPA for data | ModemManager; needs a SIM | 2026-12-24: firmware boots on copies of its data. Nothing else tried |
| Calls | DSP voice path | Proof of concept | Reverse engineer | No |
| Fingerprint | Chipone HAL and probably `chipone7318` | No | TrustZone app, hardest | No |
| SAR sensor | AW9610x (1-0012) | No | Port | No |
| FM radio | RTC6226 | No | Port | No |
| Vibrator | PMIC LDO | To check | Verify | No |
| PA boost | TPS61280A (0-0075) | Yes | Verify | No |
| microSD | Slot | Yes | Needs a card | No |
| NFC | Not fitted (`ro.vendor.hw.nfc=false`) | n/a | None | n/a |

Podman can't run on stock: its config has no `USER_NS`, `PID_NS`, `SYSVIPC`, `POSIX_MQUEUE`, `CGROUP_PIDS` or `CGROUP_DEVICE`.

WadOS's kernel can: `podman run`, limits, user namespaces and container networks all passed on the phone (2026-12-24, from RAM).
