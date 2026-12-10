#!/bin/bash
# Build the ppu_rotate_immediate_sweep probe: the fixed-point rotate
# instructions whose rotate count is an immediate.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_rotate_immediate_sweep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
