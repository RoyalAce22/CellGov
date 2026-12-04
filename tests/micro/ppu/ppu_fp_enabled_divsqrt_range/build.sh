#!/bin/bash
# Build the ppu_fp_enabled_divsqrt_range probe: what fdivs and fsqrts
# write under OE and UE when an operand lies outside the single range.
NAME=ppu_fp_enabled_divsqrt_range
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
