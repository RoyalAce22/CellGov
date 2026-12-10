#!/bin/bash
# Build the ppu_fp_arith_edge_cross_2 probe: the scalar floating-point
# arithmetic and multiply-add instructions: fsub., fsubs, fsubs., fmul
# and fmul.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_arith_edge_cross_2
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
