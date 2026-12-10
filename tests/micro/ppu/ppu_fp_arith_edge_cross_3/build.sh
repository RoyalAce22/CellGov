#!/bin/bash
# Build the ppu_fp_arith_edge_cross_3 probe: the scalar floating-point
# arithmetic and multiply-add instructions: fmuls, fmuls., fdiv, fdiv.
# and fdivs.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_arith_edge_cross_3
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
