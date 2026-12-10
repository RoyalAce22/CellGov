#!/bin/bash
# Build the ppu_shift_edge_cross_2 probe: the fixed-point shift
# instructions: srad, srad., sraw and sraw.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_shift_edge_cross_2
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
