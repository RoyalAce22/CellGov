#!/bin/bash
# Build the ppu_fp_divsqrt_modes probe: fdiv, fdivs, fsqrt and fsqrts in
# each FPSCR rounding mode, their special operands, and the single forms
# on operands single format cannot hold.
NAME=ppu_fp_divsqrt_modes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
