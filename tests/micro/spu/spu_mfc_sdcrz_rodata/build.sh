#!/bin/bash
# Build the spu_mfc_sdcrz_rodata microtest: a hardware probe of an
# SPU sdcrz (set data cache range to zero) over blocks that start in a
# writable page and run into the page of the program's read-only data.
#
# The probe links with the toolchain's own link script, rearranged so
# that the read-write segment comes first and fills its 64 KiB page, and
# the read-only segment starts in the next page.
NAME=spu_mfc_sdcrz_rodata
SPU=c
mkdir -p /src/build
python3 - <<'PY'
import re

src = open("/usr/local/ps3dev/ppu/powerpc64-ps3-elf/lib/lv2.ld").read()
read_only = src.index("\t.rodata         :")
data = src.index("\t.data           :\n")
rsx = src.index("\t. = ALIGN(256M);\n\n\t.rsx_image")
fill = "\t\t. = ALIGN(64 / 8);\n\t}"
assert fill in src[data:rsx]
tail = src[data:rsx].replace(fill, "\t\t. = ALIGN(64 / 8);\n\t\t. = ALIGN(64K);\n\t}", 1)
src = src[:read_only] + tail + src[read_only:data] + src[rsx:]
open("/src/build/layout.ld", "w").write(src)
PY
PPU_CFLAGS="-T /src/build/layout.ld"
export CGOV_PS3_CFLAGS="$PPU_CFLAGS"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
