#!/bin/bash
# Build the ppu_fp_addmul_edges probe: fadd, fsub and fmul, double and
# single, on NaN, infinity, zero and denormal operands, on sums whose
# smaller operand is only a sticky bit, and on single-precision operands
# single format cannot hold beside other classes.
NAME=ppu_fp_addmul_edges
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
