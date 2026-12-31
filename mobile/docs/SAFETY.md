# Safety

- **Every write to the phone needs the owner's go-ahead**, naming the partition. `fastboot boot` writes nothing.
- **Anything that needs hands on the phone: ask if they're there first.**
- **Never write:** `xbl`, `xbl_config`, `abl`, `tz`, `rpm`, `hyp`, `keymaster`, `devcfg`, `persist`, `modemst1`, `modemst2`, `fsg`, `fsc`, `utags`, `hw`, or the partition tables.
- **`vendor_boot`, `dtbo` and `init_boot` stay stock.** The bootloader builds its device tree from them before it starts anything. W-Floyd's notes say it won't hand over with replaced ones. (Pocketblue's flash scripts erase `dtbo`: don't copy that.)
- **The backup is this phone's identity.** It never leaves this computer's private folder, and one phone's is never written to the other.
- **The spare phone stays on Android**, as the reference.
- **Fedora's modem services use the phone's identity partitions.** Its `rmtfs.service` serves the modem its own partitions (read-only, so far), and `tqftpserv-populate-readwrite` mounts `persist`, where mounting alone can write. The image replaces the first with copies in `/var/lib/rmtfs`, and masks the second and `rmtfs-dir`. `os/tests/image-check` checks it.
- **The modem runs on copies.** In the trial, `rmtfs` serves it copies of its data from RAM, never the partitions, and every disk stays read-only.

## Bootloader facts (from W-Floyd's pmaports)

An image built this way starts on our phone (2026-12-24). What happens without each of these wasn't tried.

- `fastboot boot` takes the device tree, command line and ramdisk from flash and ignores ours. So both are built into the kernel (`CONFIG_BUILTIN_DTB`, `CONFIG_INITRAMFS_SOURCE`).
- It wants boot header version 4, and an arm64 Image whose `text_offset` is 0.

## What the install will write

`scripts/install.sh`, a step at a time; `install.sh vm` does all of it on a virtual phone. The part that runs on the phone (`install/on-phone`) refuses any other partition by name.

1. `prepare`, on this computer: the system in one filesystem of the phone's exact size. Only what's in use is written, with nothing where there's nothing, so none of Android's data can be read as ours.
2. `slot`: Android has marked slot A as working. **Android updates itself:** on 2026-12-30 one was 61% in when Wi-Fi was turned off. Once it's done, the next start is from slot B, whose firmware is another. Keep Wi-Fi off until the install.
3. `ram`, `check`: the small root from RAM; the phone and firmware of the backup; every disk read-only. A disk's own lock covers all of its partitions, so to write one, the installer opens the disk and that partition; it goes on only if every other partition still has its own lock.
4. **`boot_a write`**, then a restart: does the bootloader start our boot stage, and is the slot still marked? Android's data is untouched so far, and `stock write` takes this back.
5. **`userdata write`**: erases Android's data. Everything is read back and compared before the phone's own files go in.


- **`userdata`:** one ext4 filesystem with everything, `/boot` as a folder in it. This erases Android's data.
- **`boot_a`:** the boot stage, as large as the partition and with a footer like stock's. Stock's `vbmeta` has the hash of stock's `boot`: an unlocked bootloader should go on with a warning. W-Floyd's notes say `vbmeta` has to be written too. **Not so here:** ours started from `boot_a` with stock's `vbmeta` untouched (2026-12-30).
- **The bootloader's count of tries.** Writing `boot_a` took its mark from `slot-successful: yes` to `no`, with 7 tries. Android marks itself working; our boot stage doesn't yet. After 7 starts the bootloader would leave slot A, and slot B is marked unbootable. The mark is in the partition table's entry for `boot_a`, which is on the list above. **What works, and leaves the table alone:** let Android start and mark the slot, then write `boot_a` from our own RAM image, not with `fastboot flash`: only the bootloader's flashing resets the mark. Read it with `fastboot getvar slot-successful:_a` before and after. The mark survived the write and every start since, with the count of tries still at 6 (2026-12-30). If it's ever lost, stop and ask.

**Installed (2026-12-30).** Two things the virtual phone couldn't show:

- For its first minute `rescue/init` locks every disk again each second, so a write in that time is refused halfway. The installer waits for two minutes of uptime now.
- **The system runs with SELinux enforcing; from RAM it only warned** (nothing has labels there). So "it worked from RAM" says nothing about permissions: look for `avc:  denied` in a RAM start's journal too. It cost the first wadspace its screen (`wados-phone.cil`).

## An update that doesn't start

The running system says that it came up (`wados-phone/started`: wadd, and the shell for 20 s). The boot stage counts how often it tried one that never has, and after three times starts the one before it. That count is the only thing it writes, in `userdata`. A new system that isn't up after 5 minutes restarts by itself, as does one that fails before that (`rd.emergency=reboot`, `panic=10`, the watchdog). Tried in virtual machines only.

## What isn't protected

**The storage isn't encrypted.** Somebody with the phone in hand, a cable and time can read it: the PIN guards the screen, not the storage, and the bootloader is unlocked.

## Storage and power, compared with the official kernel (2026-12-30)

- Storage: three small additions for this chip (its PHY's table and two clock speeds). Every partition was read three times through it with no error, and the install wrote 4 GB that read back the same (2026-12-30).
- Every rail's limits are within stock's, but L17 (Wi-Fi), whose range is wider: 1.152 to 1.384 V against stock's 1.220 to 1.304.
- The kernel asks for no voltage of its own on rails with a range, so storage keeps what the bootloader set.

## The way back to Android

The owner has no Windows computer for Motorola's Software Fix, so it's the phone's own backup (their choice, 2026-12-24). It has every partition but `userdata`, from the build that's on the phone. Step 1 is rehearsed, step 2 isn't tried:

1. `fastboot flash boot_a` with the backup's `boot_a.img`.
2. Erase `userdata`, and `metadata`, which holds its keys. Android sets itself up as new; the owner has nothing on it to keep.

**Rehearsed (2026-12-24), with the owner's go-ahead:** the backup's `boot_a` written to `boot_a`, read back identical, and Android started from it in 38 s. The backup can't help if the bootloader itself breaks, and the install never writes that.

## Charging

**Tested on the phone up to a full charge, and on in the image since 2026-12-30.** A change to the driver or its limits is tried again (`ram.sh charge faults`, then `watch`), with someone there, before it goes in the image.

- Stock, on this phone, reports a 4.53 V maximum and 4 A. The tree sets 4.40 V and 3 A, which is more cautious.
- **Nothing in the tree's charging path protects by temperature.** Its author's notes: the pack's thermistor is on the fuel gauge, so the charger's own temperature input is unconnected, and mainline has no temperature zones for this chip. Stock derates to 4.25 V below 15 C and 4.20 V above 45 C.
- **Worse, on our phone the tree's driver starts charging and then isn't there.** It sets the charger going, then waits for a Type-C controller this phone doesn't have. Never enable that node without our patch.
- **Our patch** (`kernel/patches/0001`) keeps charging off unless a fresh, believable temperature allows it. Below 0 C and from 50 C there's none; between, never above stock's limits. It's off while asleep, at shutdown, when the driver goes, and when the gauge can't be read. `build.sh test` checks the arithmetic. **On the phone (2026-12-24, `trial.sh charge`):** charges at 28.5 C, stops at a pretend 60 C and -5 C, lowers its limits at 47 C, and unloading it turns charging off. Not tried there: a gauge that stops answering, sleep, shutdown, a full charge, or a fast charger (this was a computer's USB port).
- **Tried on the phone, 2026-12-30** (`ram.sh charge faults`): it stops at a pretended 60 C and -5 C, takes the lower limits at 47 C, and starts again after. With the gauge gone the driver goes too, and comes back with it. **Found there:** as the driver left it reset the chip, whose own watchdog then put back the power-on values after 40 s, with charging allowed and nothing watching. The patch now turns that watchdog off; the chip's registers say it's still off after 50 s.
- **A full charge on a wall charger, 2026-12-30** (`ram.sh charge watch`, from 91%): the input goes from 500 mA to 2400, the current falls to 237 mA, then the chip says Full and stays so for ten minutes. Never over 4.399 V or 30 C. The gauge says 94% there: it counts to stock's 4.5 V. An unplugged cable hung adbd in the first run, whose recording was lost; now it's started again when the cable goes, and `ram.sh run` also goes by Wi-Fi.
- **From 17% to full, the same day, on the same charger:** 2 h 28 min, at most 2248 mA into the battery, 4.400 V and 34 C, with the phone started and its screen left alone. Then Full for ten minutes; it says 100% there now (`kernel/patches/0004`). Between 18% and 100% 3573 mAh went in, so what we use is about 4300 mAh, and to stock's 4.5 V it would be about 4500 of the 5000 it had new. That leans on the gauge's own current and percentage: give or take several percent. Android's charge counter says nothing about it: it's the percentage times 50 mAh.
- **Not tried:** charging in a warm room or while the phone works hard, a real battery over 45 C or under 15 C (only pretended), and a phone that's off with the cable in.
- **What it can't catch:** a kernel that hangs while charging (the charger keeps its last limits), or a gauge that keeps answering with one wrong temperature. The image turns the SoC's watchdog on for the first (30 s; on the phone, one nobody fed restarted it after 34 s. A real freeze while charging wasn't tried).
- The gauge's temperature looks right so far (27.0 to 27.5 C under mainline). Stock's `factory_mode_ntc_exist = 0` is still unexplained: compare both kernels' readings before trusting it.
- **After the install nothing else charges this phone:** Android's kernel is gone. So the tests came before the install.
- On a computer's port the charger takes 500 mA, of which the phone itself needs most (W-Floyd measured 65 mA left for the battery). A full charge has to be tried on a wall charger.
- A chip no driver has touched has its power-on values: charging allowed to 4.2 V, 500 mA from a computer, and no regard for temperature. On a computer's cable the phone still ran down in our trials, so keep them short.
- The OS image loads the driver by itself; `os/tests/image-check` checks that it does, and that it's the guarded one.
- The rescue image has no charger driver, and the trial's is a module only `trial.sh charge` loads. The rescue image disables the charger's I2C bus: the hardware stays as the bootloader left it.
