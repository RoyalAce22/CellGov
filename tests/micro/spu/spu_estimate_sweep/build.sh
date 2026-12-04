#!/bin/bash
# Build the spu_estimate_sweep microtest: a hardware probe comparing
# a model of frest and frsqest with the SPU over all 2^32 inputs.
NAME=spu_estimate_sweep
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
