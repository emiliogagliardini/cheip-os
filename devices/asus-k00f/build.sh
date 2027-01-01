#!/bin/sh
# Builds the kernel and device packages of the Asus K00F.
#   build.sh <pmaports-dir> <repo-dir>
# pmbootstrap must be installed and initialised. Contains no vendor files.
# After `pmbootstrap export`, run tools/rk-bootimg-id.py on boot.img.
set -eu
APORTS=$1
HERE=$2/devices/asus-k00f
T=$APORTS/device/testing
rm -rf "$T/linux-asus-k00f" "$T/device-asus-k00f"
cp -r "$HERE/linux-asus-k00f" "$HERE/device-asus-k00f" "$T/"
cp "$HERE"/kernel/*.patch "$HERE/kernel/config-additions" "$T/linux-asus-k00f/"
pmbootstrap config device asus-k00f
pmbootstrap checksum linux-asus-k00f
pmbootstrap checksum device-asus-k00f
pmbootstrap -y build --arch armv7 linux-asus-k00f
pmbootstrap -y build --arch armv7 device-asus-k00f
