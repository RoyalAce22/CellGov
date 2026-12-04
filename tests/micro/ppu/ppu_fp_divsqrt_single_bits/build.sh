#!/bin/bash
# Build the ppu_fp_divsqrt_single_bits probe: fdivs and fsqrts on double
# operands inside the single exponent range that carry fraction bits
# below single precision.
NAME=ppu_fp_divsqrt_single_bits
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
