#!/bin/bash
# Build the ppu_rotate_edge_cross_1 probe: the fixed-point rotate
# instructions: rldcl, rldcl. and rldcr.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_rotate_edge_cross_1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
