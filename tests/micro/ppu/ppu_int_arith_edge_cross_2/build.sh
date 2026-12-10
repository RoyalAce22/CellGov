#!/bin/bash
# Build the ppu_int_arith_edge_cross_2 probe: the fixed-point add,
# subtract, multiply and divide instructions: divdu, divdu., divw,
# divw., divwu, divwu., mulhd, mulhd. and mulhdu.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_int_arith_edge_cross_2
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
