#!/bin/bash
# Build the ppu_fpscr_rules probe: the FPSCR's own rules over two or
# three words. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_fpscr_rules
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
