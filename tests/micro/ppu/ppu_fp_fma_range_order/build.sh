#!/bin/bash
# Build the ppu_fp_fma_range_order probe: the single multiply-add forms
# on an operand out of the single range beside other operand classes.
NAME=ppu_fp_fma_range_order
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
