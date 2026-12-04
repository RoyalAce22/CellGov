#!/bin/bash
# Build one microtest: the reference ELF under $OUT and, through
# package_ps3.sh, its console package under $OUT/ps3/.
#
# A test's build.sh sets the settings below and then sources this file
# as its last line:
#
#   NAME=spu_dma_list
#   SPU=c
#   . "${COMMON:-/src/../../support/common}/build_microtest.sh"
#
# Requirements -- any environment providing:
#   1. the ps3dev toolchains (powerpc64-ps3-elf-gcc and spu-gcc),
#      PSL1GHT and its tools (sprxlinker, make_self, make_self_npdrm,
#      sfo), installed under $PS3DEV / $PSL1GHT (default
#      /usr/local/ps3dev, the ps3toolchain standard prefix; override
#      via env),
#   2. python3 (for patch_toc.py, patch_ctrl_flags.py and
#      SPU_EMBED=words),
#   3. the test directory mounted at /src and this directory,
#      tests/micro/support/common, at /common (or as /src/../../support/common).
#
# Any ps3dev+PSL1GHT container works; the pinned one is built from
# tests/micro/support/toolchain/Dockerfile:
#
#   docker build -t ps3dev tests/micro/support/toolchain
#   docker run --rm -v /path/to/<test>:/src \
#       -v /path/to/common:/common \
#       -e COMMON=/common ps3dev bash /src/build.sh
#
# Git Bash on Windows rewrites the /src and /common mount targets to
# Windows paths, which leaves stray "<dir>;C" directories on the host;
# prefix the command with MSYS_NO_PATHCONV=1 there.
#
# Settings. NAME is required; every other setting is optional.
#   NAME         the test ID, or a family's case ID; the reference ELF
#                is $OUT/$NAME.elf
#   OUT          the build directory (default /src/build); a family
#                passes build/<case ID>
#   CRT0         the start file (default common/crt0.S)
#   CRT0_CFLAGS  extra flags for assembling CRT0
#   PPU_CFLAGS   extra compiler flags for the reference ELF, such as
#                -mcpu=cell or -maltivec; the console relink takes
#                CGOV_PS3_CFLAGS instead
#   PPU_LIBS     extra libraries ahead of -llv2 -lsysmodule -lrt, for
#                the reference link and the console relink
#   PRX_STUBS=1  also link PSL1GHT's lv2-sprx.o, and fix the import
#                stubs with sprxlinker, for a program that imports a
#                firmware library such as libgcm
#   SPU          the SPU program: none (default); c, spu/main.c built
#                with -lsputhread; asm, spu/main.S built with no start
#                files and entry _start
#   SPU_CFLAGS   extra SPU compiler flags
#   SPU_SOURCES  extra SPU sources, after the main one
#   SPU_EMBED    how the PPU program reaches the SPU program:
#                none (default), spu_main.elf in the console package
#                beside the EBOOT; blob, the local-store image
#                spu_blob.bin and its load address and entry in
#                spu_blob.h; words, the .text words as SPU_PROGRAM[] in
#                spu_program.h. The PPU program includes a header by its
#                path under /src/build.
#
# The PPU program is ppu/main.c. A test with a cases.tsv and no
# ppu/main.c builds common/cases/main.c, the shared cgov_cases_main()
# driver, with its ppu/ on the include path for the rendered cases.h.
#
# The console package reads the CGOV_PS3_* variables package_ps3.sh
# lists. A build.sh exports the ones it needs, such as
# CGOV_PS3_CTRL_FLAGS1 and CGOV_PS3_RESULT_IN_USRDIR, before the
# driver line; the driver passes PPU_LIBS as CGOV_PS3_LIBS and OUT as
# CGOV_BUILD_DIR.
set -e

: "${NAME:?build_microtest.sh: set NAME before sourcing it}"

PS3DEV="${PS3DEV:-/usr/local/ps3dev}"
PSL1GHT="${PSL1GHT:-$PS3DEV}"
PPU_PREFIX="powerpc64-ps3-elf"
SPU_PREFIX="spu"

COMMON="${COMMON:-/src/../../support/common}"
OUT="${OUT:-/src/build}"
mkdir -p "$OUT"

ppu_source=/src/ppu/main.c
ppu_include=()
if [ ! -f "$ppu_source" ] && [ -f /src/cases.tsv ]; then
    ppu_source="$COMMON/cases/main.c"
    ppu_include=(-I/src/ppu)
    export CGOV_PS3_CFLAGS="${CGOV_PS3_CFLAGS:-} -I/src/ppu"
fi

siblings=()
case "${SPU:-none}" in
    none) ;;
    c)
        echo "=== Building SPU program ==="
        ${SPU_PREFIX}-gcc \
            -I${PSL1GHT}/spu/include \
            -L${PSL1GHT}/spu/lib \
            -O2 -Wall ${SPU_CFLAGS:-} \
            -o "$OUT/spu_main.elf" \
            /src/spu/main.c ${SPU_SOURCES:-} \
            -lsputhread
        ;;
    asm)
        echo "=== Building SPU program ==="
        ${SPU_PREFIX}-gcc \
            -nostdlib -nostartfiles \
            -Wl,-e,_start ${SPU_CFLAGS:-} \
            -o "$OUT/spu_main.elf" \
            /src/spu/main.S ${SPU_SOURCES:-}
        ;;
    *)
        echo "build_microtest.sh: SPU=$SPU is not none, c or asm" >&2
        exit 1
        ;;
esac

case "${SPU_EMBED:-none}" in
    none)
        if [ "${SPU:-none}" != none ]; then
            siblings=("$OUT/spu_main.elf")
        fi
        ;;
    blob)
        echo "=== Flattening the SPU program into one local-store blob ==="
        # The blob starts at the first PT_LOAD's address; objcopy fills
        # any gap between segments with zeros, as a local store loaded
        # segment by segment would hold.
        ${SPU_PREFIX}-objcopy -O binary "$OUT/spu_main.elf" "$OUT/spu_blob.bin"
        LS=$(${SPU_PREFIX}-readelf -l -W "$OUT/spu_main.elf" | awk '$1 == "LOAD" { print $3; exit }')
        ENTRY=$(${SPU_PREFIX}-readelf -h "$OUT/spu_main.elf" | awk '/Entry point address/ { print $4 }')
        [ -n "$LS" ] && [ -n "$ENTRY" ] || { echo "no PT_LOAD or entry in spu_main.elf"; exit 1; }
        cat > "$OUT/spu_blob.h" <<EOF
/* Written by build.sh from spu_main.elf. */
#define SPU_BLOB_LS    ${LS}u
#define SPU_BLOB_ENTRY ${ENTRY}u
EOF
        cat "$OUT/spu_blob.h"
        ;;
    words)
        echo "=== Embedding SPU program ==="
        ${SPU_PREFIX}-objcopy -O binary -j .text "$OUT/spu_main.elf" "$OUT/spu_main.bin"
        python3 - "$OUT/spu_main.bin" "$OUT/spu_program.h" <<'PY'
import sys
data = open(sys.argv[1], "rb").read()
assert len(data) % 4 == 0, len(data)
words = [int.from_bytes(data[i:i + 4], "big") for i in range(0, len(data), 4)]
body = ",\n".join("    0x%08xu" % w for w in words)
with open(sys.argv[2], "w") as out:
    out.write("/* Generated by build.sh from spu/main.S. */\n")
    out.write("static const unsigned int SPU_PROGRAM[] = {\n%s\n};\n" % body)
PY
        ;;
    *)
        echo "build_microtest.sh: SPU_EMBED=$SPU_EMBED is not none, blob or words" >&2
        exit 1
        ;;
esac

echo "=== Assembling the start file ==="
${PPU_PREFIX}-gcc ${CRT0_CFLAGS:-} -c -o "$OUT/crt0.o" "${CRT0:-$COMMON/crt0.S}"

prx_stubs=()
if [ "${PRX_STUBS:-0}" = 1 ]; then
    # lv2-sprx.o carries the PRX parameter record that names the import
    # stubs; sprxlinker fixes the stubs up after the link, as
    # package_ps3.sh does for the console.
    prx_stubs=("$(${PPU_PREFIX}-gcc -print-file-name=lv2-sprx.o)")
fi

echo "=== Linking PPU program ==="
# -nostartfiles: skip PSL1GHT's CRT0, which uses rldicr, and link the
# start file above instead.
${PPU_PREFIX}-gcc \
    -nostartfiles \
    -I${PSL1GHT}/ppu/include \
    -I"$COMMON" "${ppu_include[@]}" \
    -L${PSL1GHT}/ppu/lib \
    -O2 -Wall ${PPU_CFLAGS:-} \
    -o "$OUT/$NAME.elf" \
    "$OUT/crt0.o" "${prx_stubs[@]}" \
    "$ppu_source" \
    ${PPU_LIBS:-} -llv2 -lsysmodule -lrt

echo "=== Patching TOC and rldicr ==="
python3 "$COMMON/patch_toc.py" \
    "$OUT/$NAME.elf" \
    "${PPU_PREFIX}-readelf" \
    "${PPU_PREFIX}-nm"
if [ "${PRX_STUBS:-0}" = 1 ]; then
    sprxlinker "$OUT/$NAME.elf"
fi
ls -la "$OUT/$NAME.elf"

export CGOV_BUILD_DIR="$OUT"
if [ -n "${PPU_LIBS:-}" ]; then
    export CGOV_PS3_LIBS="$PPU_LIBS"
fi
bash "$COMMON/package_ps3.sh" "$NAME" "$ppu_source" "${siblings[@]}"
