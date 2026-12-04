#!/bin/bash
# Build the ppu_fp_scalar_rules probe: FR, FI and UX after a rounding,
# single results in double format, frsp of a NaN, the exact zero sum
# sign, the invalid-operation causes and fmadd NaN selection.
NAME=ppu_fp_scalar_rules
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
