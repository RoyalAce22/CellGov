#!/bin/bash
# Build the ppu_store_offset_rodata_page microtest: a hardware probe of a
# PPU store to a read-write segment that starts 0x800 bytes into a
# 64 KiB page of its own. It is the control of ppu_store_shared_rodata_page,
# whose read-write segment starts at the same offset in the page of the
# read-only segment.
#
# The probe links with the toolchain's own link script, rearranged so
# that the read-write segment starts 0x800 bytes into the page after the
# read-only segment's, with one line of the program, and every other
# read-write byte starts in the page after that.
NAME=ppu_store_offset_rodata_page
mkdir -p /src/build
python3 - <<'PY'
src = open("/usr/local/ps3dev/ppu/powerpc64-ps3-elf/lib/lv2.ld").read()
page = "\t. = ALIGN(64K);\n\n\t.data "
assert src.count(page) == 1
src = src.replace(
    page,
    "\t. = ALIGN(64K) + 0x800;\n\t.cgov_shared : { *(.cgov_shared) } : hdr_sdata\n\t. = ALIGN(64K);\n\n\t.data ",
)
open("/src/build/layout.ld", "w").write(src)
PY
PPU_CFLAGS="-T /src/build/layout.ld"
export CGOV_PS3_CFLAGS="$PPU_CFLAGS"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
