#!/bin/bash
# Build the ppu_int_arith_edge_cross_1 probe: the fixed-point add,
# subtract, multiply and divide instructions: add, add., addc, addc.,
# adde, adde., addi, addic, addic., addis, addme, addme., addze, addze.,
# divd and divd.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_int_arith_edge_cross_1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
