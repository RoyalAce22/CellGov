#!/bin/bash
# Build the ppu_fp_addmul_modes probe: fadd, fsub and fmul in each FPSCR
# rounding mode, and the single-precision arms on operands single format
# cannot hold.
NAME=ppu_fp_addmul_modes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
