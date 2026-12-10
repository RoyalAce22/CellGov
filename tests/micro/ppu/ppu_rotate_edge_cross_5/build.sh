#!/bin/bash
# Build the ppu_rotate_edge_cross_5 probe: the fixed-point rotate
# instructions: rlwimi, rlwimi., rlwinm and rlwinm.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_rotate_edge_cross_5
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
