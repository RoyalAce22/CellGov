#!/bin/bash
# Build the ppu_fp_fma probe: the scalar floating-point multiply-add
# instructions. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_fp_fma
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
