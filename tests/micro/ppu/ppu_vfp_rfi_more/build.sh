#!/bin/bash
# Build the ppu_vfp_rfi_more probe: vrfin, vrfiz, vrfip and vrfim
# on NaNs, zeros and integers, with VSCR read back after each. ppu/cases.h
# is rendered from cases.tsv by the cellgov_ppu test console_cases and
# committed.
NAME=ppu_vfp_rfi_more
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
