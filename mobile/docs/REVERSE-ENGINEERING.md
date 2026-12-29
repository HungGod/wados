# What still needs working out

For each part: Motorola's GPL source first, then the live stock device tree and logs, and closed binaries (with REA) only for what's left. The stock device tree **from our phone** is the authority. The community mirror of Motorola's trees isn't exact: its `khaje-fogona-display.dtsi` describes 1080x2400 panels.

Paths are in `~/.cache/wados-mobile`.

## USB-C: AW35616. A port, probably small

- Vendor driver: `vendor-modules/drivers/usb/typec/mmi_tcpc/tcpc_aw35616.c`. Node: `vendor-devicetrees/qcom/aw35616.dtsi` (I2C 0x60 on SE1, interrupt on GPIO 84).
- Its device ID (0x01, vendor 0x06), control (0x02), interrupt (0x03) and status (0x04) registers match mainline's `drivers/usb/typec/wusb3801.c`, bit for bit.
- Differences: 0x05 is a second status register here, where the WUSB3801 has its reset (this chip's is 0x06). 0x07 and 0x08 are USB vendor ID registers, where that driver writes test registers as a workaround. So it needs a variant in the driver, not just a new compatible.
- Also needed: `wusb3801` doesn't drive a USB role switch, so check how dwc3 learns its role, and the charger's `power-supplies` link.

## Front camera. Confirm, then a sensor driver

- Android reports 3280x2464 pixels with a 3264x2448 active area. The phone ships Motorola modules for `s5k4h7` (Sunny) and `ov08f` (TS-Precision); the array size suggests the first. An I2C probe settles it: 0x2d is S5K4H7, 0x10 is OV08F10.
- No S5K4H7 source in the vendor kernel: cameras are configured from userspace. The register tables are in `/vendor/lib64/camera/com.qti.sensor.mot_s5k4h7.so`. That's an REA job.

## Calls. Reverse engineering

- The tree has a voice proof of concept (`q6apm-voice-poc.c`) that opens stock's DSP graphs, and pmaports has `fogona-voice-graphs`. Needs a SIM.
- Closed parts: the calibration in `/vendor/etc/acdbdata` and the audio HAL.

## Fingerprint. Reverse engineering, may prove infeasible

- The kernel half is small and open: `vendor-modules/drivers/input/misc/chipone_fps_mmi_v1` (interrupt GPIO 83, reset 104, power 108). It only handles power, reset and the interrupt.
- The sensor's SPI bus and the matching belong to a TrustZone app, reached through `chipone.fingerprint.default.so`. Linux needs a way to load that app (mainline's `qseecom` support is narrow) and its command protocol.
- Decide after reading the library: work through the app, or drop the feature.

## SAR and FM. Ports, low priority

- SAR: `vendor-modules/drivers/misc/awinic/sarsensor/aw9610x`. It lowers radio power near the body, so it matters before the phone is used for calls at the ear.
- FM: `radio_i2c_rtc6226_qca` is loaded on stock; find its source.
