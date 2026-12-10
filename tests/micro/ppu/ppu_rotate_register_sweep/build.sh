#!/bin/bash
# Build the ppu_rotate_register_sweep probe: the fixed-point rotate
# instructions whose rotate count comes from a register.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_rotate_register_sweep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
