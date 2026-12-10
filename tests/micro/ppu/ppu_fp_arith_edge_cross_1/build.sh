#!/bin/bash
# Build the ppu_fp_arith_edge_cross_1 probe: the scalar floating-point
# arithmetic and multiply-add instructions: fadd, fadd., fadds, fadds.
# and fsub.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_arith_edge_cross_1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
