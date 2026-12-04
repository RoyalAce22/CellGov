#!/bin/bash
# Build the ppu_fp_unary probe: the scalar floating-point square
# roots, estimates, select, moves, round, conversions and compares.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_unary
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
