#!/bin/bash
# Build the ppu_fpscr_ops probe: the FPSCR move instructions.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fpscr_ops
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
