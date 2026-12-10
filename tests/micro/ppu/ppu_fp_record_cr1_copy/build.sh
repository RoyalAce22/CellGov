#!/bin/bash
# Build the ppu_fp_record_cr1_copy probe: the CR1 copy of FPSCR bits
# 0:3 made by the scalar floating-point arithmetic record forms.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_record_cr1_copy
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
