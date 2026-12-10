#!/bin/bash
# Build the spu_mfc_lock_line_segment microtest: a hardware probe of the
# lock-line commands on lines of program segments that carry no SPU flag.
#
# The stock link script gives every read-only segment the SPU read flag.
# The probe links with a copy that adds a segment of PF_R alone, with no
# SPU flag, between the read-only data and the uninitialized data, and
# puts one line in it with the .plain_rodata section: a line that is
# read-only and untranslated by the MFC at once.
NAME=spu_mfc_lock_line_segment
SPU=c
STOCK=/usr/local/ps3dev/ppu/powerpc64-ps3-elf/lib/lv2.ld
SCRIPT=/src/build/lv2_plain_rodata.ld
mkdir -p /src/build
sed -e '/^[[:space:]]*hdr_srodata[[:space:]]*PT_LOAD/a\
\thdr_plain\tPT_LOAD\t\t\t\t\tFLAGS(0x04);' \
    -e '/^[[:space:]]*\.spu_image[[:space:]]*:/a\
\t. = ALIGN(64K);\
\t.plain_rodata : { *(.plain_rodata) } : hdr_plain' \
    "$STOCK" > "$SCRIPT"
if ! grep -q 'hdr_plain.*FLAGS(0x04);' "$SCRIPT" ||
   ! grep -q '\.plain_rodata : .* : hdr_plain' "$SCRIPT"; then
    echo "build.sh: the link script did not take the plain segment" >&2
    exit 1
fi
PPU_CFLAGS="-T $SCRIPT"
export CGOV_PS3_CFLAGS="-T $SCRIPT"
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
