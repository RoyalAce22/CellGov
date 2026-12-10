#!/bin/bash
# Build the ppu_add_subtract_sweep probe: the fixed-point add and
# subtract instructions over the general-purpose registers.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_add_subtract_sweep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
