#!/bin/bash
# Build the ppu_fp_fma_modes probe: the fused multiply-add forms in each
# FPSCR rounding mode.
NAME=ppu_fp_fma_modes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
