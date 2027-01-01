#!/usr/bin/env python3
"""Write the Rockchip id in an Android boot image, or check it.

    rk-bootimg-id.py [--check] boot.img

Rockchip's mkbootimg also hashes the tags address, page size, two reserved
words, name and command line. The stock K00F images carry this id; whether
the bootloader refuses others is not known, so ours are made the same way.
"""
import hashlib
import struct
import sys

MAX_SIZE = 0x10000 * 512  # recovery partition
MAX_RAMDISK = 0x01800000  # initrd= in kernel/config-additions


def rk_id(d):
    if d[:8] != b"ANDROID!":
        sys.exit("not an Android boot image")
    ksize, _, rsize, _, ssize, _, _, page = struct.unpack_from("<8I", d, 8)
    h, off = hashlib.sha1(), page
    for size in (ksize, rsize, ssize):
        part = d[off:off + size]
        if len(part) != size:
            sys.exit("the image is cut")
        h.update(part + struct.pack("<I", size))
        off += (size + page - 1) // page * page
    h.update(d[32:576])  # tags, page, reserved, name, cmdline
    return h.digest().ljust(32, b"\0")


def main():
    args = sys.argv[1:]
    check = args[:1] == ["--check"]
    if len(args) != 1 + check:
        sys.exit(__doc__)
    d = bytearray(open(args[-1], "rb").read())
    want = rk_id(d)
    if check:
        ok = bytes(d[576:608]) == want
        print("id ok" if ok else "id is not the Rockchip one")
        sys.exit(not ok)
    if len(d) > MAX_SIZE:
        sys.exit(f"{len(d)} bytes: larger than the recovery partition ({MAX_SIZE})")
    if struct.unpack_from("<I", d, 16)[0] > MAX_RAMDISK:
        sys.exit("the initramfs is larger than the initrd= length")
    d[576:608] = want
    open(args[-1], "wb").write(d)
    print("id", want[:20].hex())


main()
