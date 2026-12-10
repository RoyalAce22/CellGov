#!/bin/bash
# Build the ppu_int_compare_edge_cross probe: the fixed-point compare
# instructions in both widths: cmpwi, cmpdi, cmpw, cmpd, cmplwi, cmpldi,
# cmplw and cmpld.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_int_compare_edge_cross
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
