#!/bin/bash
# Build the ppu_fp_store_offsets_modes probe: the floating-point stores
# at word-aligned, doubleword-misaligned addresses, the single stores of
# NaNs with low payload bits, and every store form under a non-clear
# FPSCR. ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_store_offsets_modes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
