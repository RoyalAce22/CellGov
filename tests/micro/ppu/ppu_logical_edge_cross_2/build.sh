#!/bin/bash
# Build the ppu_logical_edge_cross_2 probe: the fixed-point logical,
# count-leading-zeros and sign-extend instructions: nor, nor., or, or.,
# orc, orc., ori, oris, xor, xor., xori and xoris.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_logical_edge_cross_2
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
