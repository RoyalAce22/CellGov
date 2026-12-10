#!/bin/bash
# Build the ppu_fp_store_edge_cross probe: the scalar floating-point
# stores: stfs, stfsu, stfsx, stfsux, stfd, stfdu, stfdx, stfdux and
# stfiwx.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_store_edge_cross
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
