#!/bin/bash
# Build the ppu_rotate_edge_cross_2 probe: the fixed-point rotate
# instructions: rldcr., rldic, rldic., rldicl, rldicl., rldicr, rldicr.,
# rldimi and rldimi.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_rotate_edge_cross_2
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
