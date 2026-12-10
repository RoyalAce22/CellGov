#!/bin/bash
# Build the ppu_int_arith_edge_cross_4 probe: the fixed-point add,
# subtract, multiply and divide instructions: subf, subf., subfc,
# subfc., subfic, subfe, subfe., subfme, subfme., subfze and subfze.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_int_arith_edge_cross_4
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
