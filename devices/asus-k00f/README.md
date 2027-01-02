# Asus MeMO Pad 10 (ME102A, K00F, asus-k00f)

Status: **the kernel boots to the initramfs debug shell** (tested on one
tablet on 2027-01-01). Display, touch, USB gadget, all the keys, cover switch,
microSD (reading), battery readings, motion sensors, speakers, headphones, the
internal microphone and the front camera work. Wi-Fi connects, Bluetooth pairs
with a phone. The rear camera has a new driver and takes pictures with the right colours.
The GPU is recognised, nothing was drawn with it yet. Cheip OS itself was never
installed.

## Which board

Asus sold two boards under this name:

| | SR2 (this port) | ME102R (not supported) |
|---|---|---|
| PMIC | Ricoh RC5T619 (i2c1, 0x32) | ACT8846 |
| Volume down | GPIO0 D5 | GPIO0 C6 |
| Touch reset / interrupt | GPIO0 A0 / A7 | GPIO1 B6 / GPIO0 D5 |

The two use different voltages and pins. Do not boot this image on an ME102R.
The Wi-Fi module name is not enough to tell them apart: look for `ricoh619`
or `act8846` in the stock kernel.

## Hardware

| Part | Chip | Status here |
|---|---|---|
| SoC | RK3188, 4x Cortex-A9, Mali-400 | kernel; `lima` finds the GPU |
| PMIC, charger, RTC | Ricoh RC5T619 | regulators, RTC, battery; power key with a new driver. Charge limits stay as the loader sets them: there are three batteries, SARADC channel 2 tells which (4.20 or 4.35 V) |
| Display | 1280x800 through an RGB to LVDS converter, backlight on PWM3 | in the device tree |
| microSD | dw_mmc, powered by LDO4 | in the device tree |
| eMMC | Samsung 16 GB | disabled on purpose: Android stays there |
| USB | DWC2 | gadget only |
| Touch | Novatek NT11003 (i2c2, 0x01) | works, `novatek-nvt-ts` with a patch: no finger ids, raw range 2816x1728 |
| Wi-Fi, Bluetooth | RTL8723BS (024c:b723, although the stock module is `8723as.ko`) | `r8723bs` connects, `hci_uart` (uart0) pairs. Bluetooth needs the clock patch (else uart0 may run at a wrong speed) and our `rtl8723bs_config.bin` without flow control (else it stops answering when idle). Power GPIO3 D0, reset GPIO3 D2, Bluetooth GPIO3 D1, 1.8 V pins |
| Audio | RT5639 (i2c4, 0x1c) | speakers, headphones and jack detection work; internal microphone on IN3P, headset microphone not tested. Needs the clock patch: without it the sound can play too fast |
| Cameras | front MT9M114 (i2c3, 0x5d), rear ST25A (i2c3, 0x35), same 8 bit bus | front works, 20 starts of 20; rear takes pictures. `rkcif` backported, with RK3188 support |
| Accelerometer, compass | KXTJ2 (0x0f), AK09911 (0x0c) | both answer; compass axes not checked |

Checked against the stock kernel (WW 3.11.0.100) of one tablet: volume keys,
cover switch, card detect, touch pins, PMIC address and interrupt, backlight
enable, panel enable, LVDS enable, USB power pin, and the 1.8 V display I/O.
Only from the sources: panel timings, regulator voltages, PWM channel.
Guesses: the LVDS data mapping and the converter model.

## Boot

The stock bootloader loads Android boot images with 16 KiB pages and knows
nothing about device trees, so ours is appended to the kernel. Its command
line has `initrd=0x62000000,0x00800000`, which would cut the initramfs at
8 MB: the kernel ignores what the bootloader passes (`CONFIG_CMDLINE_FORCE`,
no ATAG support) and has its own `initrd=` with a length of 24 MB. The
initramfs must stay below that.

The `pmos_boot_uuid` arguments are ignored too. Whether the initramfs then
finds the card by its partition labels is still to be checked.

The stock images have a Rockchip id (SHA-1 over more fields than Android's).
`tools/rk-bootimg-id.py` writes the same kind.

## Logs

- On the screen: `console=tty0`, if the display works.
- After a crash: the kernel keeps its log in 1 MB of RAM at 0x68000000
  (`ramoops`) and reboots after 30 seconds. The next boot of this same
  kernel shows it in `/sys/fs/pstore`. A power cut (power key held for 10
  seconds) erases it, and Android may overwrite it. Whether the bootloader
  leaves that memory alone is not known yet.

## Build

`build.sh <pmaports-dir> <repo-dir>`, then `pmbootstrap install`,
`pmbootstrap export` and `tools/rk-bootimg-id.py boot.img`.

## Device package

`pkg/` sets what the shared system cannot guess:

- `shell.env`: drawing on the CPU, scale 1.1, the rear camera's capture node.
- `k00f-audio.start`: codec paths of speakers, headphones and microphone. The
  speakers do not mute by themselves when headphones are plugged in yet.
- `asound.conf`: several programs at once, and a software `Master` volume.
- `k00f-camera.start`: routes the rear camera to the capture node. The camera
  app cannot use the front one yet: libcamera has no pipeline for `rkcif`.
- `rtl8723bs_config.bin`: Bluetooth settings without flow control.

The shell must be built with `CHEIP_CPU=cortex-a9`. The common armv7 updates
are built for the Cortex-A7 and would not start here.

## Install

Not ready. The plan is `boot.img` in the 32 MB `recovery` partition and the
system on a microSD, so that Android keeps starting as usual. There are no
steps yet because nobody has done it. Back up the whole eMMC first.
