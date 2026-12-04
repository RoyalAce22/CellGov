#!/bin/bash
# Build the ppu_may_trap family: one ELF and one EBOOT per row of
# cases.tsv, each holding only that row. The case ID is
# ppu_may_trap_<row ID>, and the case's outputs go to build/<case ID>/
# in the layout a one-test build.sh leaves in build/. The compiler
# defines CGOV_ROW_<row ID>, which selects the case's block of
# ppu/cases.h. ppu/cases.h is rendered from cases.tsv by the cellgov_ppu
# test console_cases and committed.
#
# Requirements -- any environment providing:
#   1. the ps3dev PPU toolchain (powerpc64-ps3-elf-gcc) and PSL1GHT,
#      installed under $PS3DEV / $PSL1GHT (default /usr/local/ps3dev;
#      override via env),
#   2. python3 (for common/patch_toc.py),
#   3. this test directory mounted at /src and the shared
#      tests/micro/common at /common (or as /src/../common).
#
#   docker run --rm -v /path/to/ppu_may_trap:/src \
#       -v /path/to/common:/common \
#       -e COMMON=/common ps3dev bash /src/build.sh [<row ID>...]
#
# With row IDs, the script builds those cases only.
#
# Git Bash on Windows rewrites the /src and /common mount targets;
# prefix the command with MSYS_NO_PATHCONV=1 there.
#
set -e

PS3DEV="${PS3DEV:-/usr/local/ps3dev}"
PSL1GHT="${PSL1GHT:-$PS3DEV}"
PPU_PREFIX="powerpc64-ps3-elf"

FAMILY=ppu_may_trap
COMMON="${COMMON:-/src/../common}"

ROWS=("$@")
if [ ${#ROWS[@]} -eq 0 ]; then
    mapfile -t ROWS < <(tail -n +2 /src/cases.tsv | cut -f1 | grep -v '^$')
fi

for ROW in "${ROWS[@]}"; do
    CASE="${FAMILY}_${ROW}"
    OUT="/src/build/$CASE"
    mkdir -p "$OUT"
    ${PPU_PREFIX}-gcc -c -o "$OUT/crt0.o" "$COMMON/crt0.S"
    ${PPU_PREFIX}-gcc -nostartfiles \
        -I${PSL1GHT}/ppu/include -I"$COMMON" -L${PSL1GHT}/ppu/lib \
        -O2 -Wall -DCGOV_ROW_"$ROW" \
        -o "$OUT/$CASE.elf" \
        "$OUT/crt0.o" /src/ppu/main.c \
        -llv2 -lsysmodule -lrt
    python3 "$COMMON/patch_toc.py" \
        "$OUT/$CASE.elf" \
        "${PPU_PREFIX}-readelf" "${PPU_PREFIX}-nm"
    ls -la "$OUT/$CASE.elf"
    export CGOV_BUILD_DIR="$OUT" CGOV_PS3_CFLAGS="-DCGOV_ROW_$ROW"
    bash "$COMMON/package_ps3.sh" "$CASE" /src/ppu/main.c
done
