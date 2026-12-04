#!/bin/bash
# Build the ppu_may_trap family: one ELF and one EBOOT per row of
# cases.tsv, each holding only that row. The case ID is
# ppu_may_trap_<row ID>, and the case's outputs go to build/<case ID>/
# in the layout a one-test build.sh leaves in build/. The compiler
# defines CGOV_ROW_<row ID>, which selects the case's block of
# ppu/cases.h. ppu/cases.h is rendered from cases.tsv by the cellgov_ppu
# test console_cases and committed.
#
# With row IDs as arguments, the script builds those cases only:
#
#   bash /src/build.sh [<row ID>...]
set -e

FAMILY=ppu_may_trap

ROWS=("$@")
if [ ${#ROWS[@]} -eq 0 ]; then
    mapfile -t ROWS < <(tail -n +2 /src/cases.tsv | cut -f1 | grep -v '^$')
fi

for ROW in "${ROWS[@]}"; do
    CASE="${FAMILY}_${ROW}"
    (
        NAME="$CASE"
        OUT="/src/build/$CASE"
        PPU_CFLAGS="-DCGOV_ROW_$ROW"
        export CGOV_PS3_CFLAGS="-DCGOV_ROW_$ROW"
        . "${COMMON:-/src/../../support/common}/build_microtest.sh"
    )
done
