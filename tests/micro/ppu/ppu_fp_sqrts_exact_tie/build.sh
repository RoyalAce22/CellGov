#!/bin/bash
# Build the ppu_fp_sqrts_exact_tie probe: fsqrts of a double whose exact
# root lies halfway between two singles, in each FPSCR rounding mode.
NAME=ppu_fp_sqrts_exact_tie
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
