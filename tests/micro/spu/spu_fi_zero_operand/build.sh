#!/bin/bash
# Build the spu_fi_zero_operand microtest: a hardware probe of fi
# with a zero-exponent RB and with underflowing results.
NAME=spu_fi_zero_operand
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
