#!/bin/bash
# Build the ppu_fp_enabled_results probe: what an FP instruction writes
# when an FPSCR exception enable bit is set.
NAME=ppu_fp_enabled_results
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
