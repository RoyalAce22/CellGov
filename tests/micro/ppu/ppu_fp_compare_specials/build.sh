#!/bin/bash
# Build the ppu_fp_compare_specials probe: fcmpu and fcmpo on denormal
# and signaling-NaN operands, with invalid-operation enabled, and from
# sticky FPSCR states. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_fp_compare_specials
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
