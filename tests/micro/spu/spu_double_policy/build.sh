#!/bin/bash
# Build the spu_double_policy microtest: a hardware probe of how
# double-precision arithmetic and the precision conversions treat
# denormals and NaNs.
NAME=spu_double_policy
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
