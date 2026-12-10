#!/bin/bash
# Build the ppu_int_arith_edge_cross_3 probe: the fixed-point add,
# subtract, multiply and divide instructions: mulhdu., mulhw, mulhw.,
# mulhwu, mulhwu., mulld, mulli, mullw, mullw., neg and neg.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_int_arith_edge_cross_3
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
