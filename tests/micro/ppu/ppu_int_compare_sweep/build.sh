#!/bin/bash
# Build the ppu_int_compare_sweep probe: the fixed-point compare
# instructions over the general-purpose registers.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_int_compare_sweep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
