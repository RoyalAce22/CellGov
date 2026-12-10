#!/bin/bash
# Build the ppu_shift_edge_cross_1 probe: the fixed-point shift
# instructions: sld, sld., slw, slw., srd, srd., srw, srw., sradi,
# sradi., srawi and srawi.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_shift_edge_cross_1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
