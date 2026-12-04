#!/bin/bash
# Package the PS3 variant of a microtest for a retail console.
#
#   package_ps3.sh <name> <ppu source> [sibling...]
#
# Called as the last step of build_microtest.sh, or of a microtest's own
# build.sh, once per case of a family, inside the same ps3dev image. It
# leaves under
# $CGOV_BUILD_DIR/ps3/ (/src/build/ps3/ by default):
#
#   <name>.elf   the PPU program relinked with -DCGOV_OUT_FILE, so the
#                CGOV frame also lands in /dev_hdd0/tmp/cgov_<name>.bin
#                (tests/micro/support/common/cgov_out.h), and with
#                -DCGOV_PS3_USRDIR, so an SPU image loads from the
#                deployed USRDIR by import from memory
#                (tests/micro/support/common/cgov_spu_load.h); TOC-patched like
#                the reference ELF but with its rldicr instructions left
#                in place, plus PSL1GHT's lv2-sprx.o so the ELF
#                carries the PRX parameter record the console's loader
#                and sprxlinker both need;
#   EBOOT.BIN    that ELF as an NPDRM SELF under one fixed content id;
#   PARAM.SFO    the title record the console needs beside it, with the
#                TITLE_ID this microtest deploys under;
#   link.txt     which start file the ELF was linked with;
#   siblings     each extra argument copied in, so a program the PPU
#                loads (spu_main.elf, child.self) sits beside the EBOOT
#                in USRDIR; for a SELF sibling, its plain ELF of the
#                same stem too, which the runner scans for the calls no
#                probe sends and does not deploy.
#
# The reference build/<name>.elf is not touched: the emulator baselines
# were recorded from it and stay valid.
#
# Measured on a retail console (CECH-2001A, 4.93 CEX, webMAN 1.47.48t):
#   - the common-crt0 link boots when /play.ps3 starts it, so
#     CGOV_PS3_PSL1GHT_CRT stays a fallback, not the default;
#   - /play.ps3 does not map /app_home to the EBOOT's USRDIR: a file
#     opened as /app_home/<name> answers CELL_ENOENT. The console
#     variant names the deployed USRDIR by its absolute path instead.
#
# Environment:
#   CGOV_PS3_APPID           TITLE_ID for PARAM.SFO (default CGOV00001)
#   CGOV_PS3_LIBS            extra libraries for the relink, ahead of the
#                            default -llv2 -lsysmodule -lrt (an RSX test
#                            passes "-lrsx -lgcm_sys")
#   CGOV_PS3_PSL1GHT_CRT=1   link with PSL1GHT's own start files instead
#                            of tests/micro/support/common/crt0.S, in case the
#                            custom start file does not boot on the console
#   CGOV_PS3_CTRL_FLAGS1     control_flags1 for the EBOOT, written over the
#                            0x40000000 (root) make_self_npdrm signs with
#                            (common/patch_ctrl_flags.py); 0 is a retail
#                            title's value
#   CGOV_BUILD_DIR           the build directory that holds crt0.o and
#                            gets ps3/ (default /src/build); a family
#                            passes the case's build/<case ID>
#   CGOV_PS3_CFLAGS          extra compiler flags for the relink, such as
#                            the -DCGOV_ROW_<row ID> that selects a
#                            family's case
#   CGOV_PS3_RESULT_IN_USRDIR=1  write the result file under the deployed
#                            USRDIR instead of /dev_hdd0/tmp, which a
#                            process without root permission may not
#                            create in; the manifest sets
#                            [ps3] result_in_usrdir = true to match
set -e

PS3DEV="${PS3DEV:-/usr/local/ps3dev}"
PSL1GHT="${PSL1GHT:-$PS3DEV}"
PPU_PREFIX="powerpc64-ps3-elf"

NAME="${1:?usage: package_ps3.sh <name> <ppu source> [sibling...]}"
PPU_SOURCE="${2:?usage: package_ps3.sh <name> <ppu source> [sibling...]}"
shift 2

OUT="${CGOV_BUILD_DIR:-/src/build}"
PS3OUT="$OUT/ps3"
COMMON="${COMMON:-/src/../../support/common}"
APPID="${CGOV_PS3_APPID:-CGOV00001}"
RESULT_FILE="/dev_hdd0/tmp/cgov_${NAME}.bin"
if [ "${CGOV_PS3_RESULT_IN_USRDIR:-0}" = "1" ]; then
    RESULT_FILE="/dev_hdd0/game/$APPID/USRDIR/cgov_${NAME}.bin"
fi
# One content id for every microtest: the console keys NPDRM on the
# EBOOT's own name, so the id need not vary per test.
CONTENT_ID="UP0001-CGOV00001_00-CELLGOVMICROTEST"

mkdir -p "$PS3OUT"

echo "=== Relinking PPU program for the console (result file $RESULT_FILE) ==="
if [ "${CGOV_PS3_PSL1GHT_CRT:-0}" = "1" ]; then
    START_FILES=()
    START_FLAGS=()
    LINK_KIND="psl1ght-crt"
else
    # lv2-sprx.o is one of PSL1GHT's default start files that
    # -nostartfiles drops. It holds no code, only the
    # .sys_proc_prx_param record that points at the import stub table;
    # sprxlinker refuses an ELF without it, and the console's loader
    # resolves the liblv2 / libsysmodule stubs through it.
    START_FILES=("$OUT/crt0.o" "$(${PPU_PREFIX}-gcc -print-file-name=lv2-sprx.o)")
    START_FLAGS=(-nostartfiles)
    LINK_KIND="common-crt0"
fi
${PPU_PREFIX}-gcc \
    "${START_FLAGS[@]}" \
    -I${PSL1GHT}/ppu/include \
    -I"$COMMON" \
    -L${PSL1GHT}/ppu/lib \
    -O2 -Wall ${CGOV_PS3_CFLAGS:-} \
    -DCGOV_OUT_FILE="\"$RESULT_FILE\"" \
    -DCGOV_PS3_USRDIR="\"/dev_hdd0/game/$APPID/USRDIR\"" \
    -o "$PS3OUT/$NAME.elf" \
    "${START_FILES[@]}" \
    "$PPU_SOURCE" \
    ${CGOV_PS3_LIBS:-} -llv2 -lsysmodule -lrt
if [ "$LINK_KIND" = "common-crt0" ]; then
    # --toc-only: the console runs rldicr correctly, and the rewrite
    # the reference ELF takes would drop the high word of a 64-bit
    # constant (common/patch_toc.py).
    python3 "$COMMON/patch_toc.py" \
        "$PS3OUT/$NAME.elf" \
        "${PPU_PREFIX}-readelf" \
        "${PPU_PREFIX}-nm" \
        --toc-only
fi
echo "$LINK_KIND" > "$PS3OUT/link.txt"

echo "=== Wrapping EBOOT.BIN ==="
sprxlinker "$PS3OUT/$NAME.elf"
make_self_npdrm "$PS3OUT/$NAME.elf" "$PS3OUT/EBOOT.BIN" "$CONTENT_ID"
if [ -n "${CGOV_PS3_CTRL_FLAGS1:-}" ]; then
    python3 "$COMMON/patch_ctrl_flags.py" "$PS3OUT/EBOOT.BIN" "$CGOV_PS3_CTRL_FLAGS1"
fi

echo "=== Writing PARAM.SFO (TITLE_ID $APPID) ==="
sfo --fromxml "$COMMON/param_sfo.xml" "$PS3OUT/PARAM.SFO" \
    --title="CellGov $NAME" --appid="$APPID"

for sibling in "$@"; do
    echo "=== Copying sibling $(basename "$sibling") ==="
    cp "$sibling" "$PS3OUT/"
    if [ "$(basename "$sibling")" = "$NAME.self" ]; then
        echo "package_ps3.sh: sibling $sibling would overwrite the relink $NAME.elf" >&2
        exit 1
    fi
    if [ "${sibling%.self}" != "$sibling" ] && [ -f "${sibling%.self}.elf" ]; then
        echo "=== Copying its plain ELF $(basename "${sibling%.self}.elf") ==="
        cp "${sibling%.self}.elf" "$PS3OUT/"
    fi
done

echo "=== PS3 package complete ==="
ls -la "$PS3OUT"
