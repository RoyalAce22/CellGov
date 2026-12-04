#!/bin/bash
# Build the spu_sweep_compare microtest: a hardware probe of the
# on-SPU compare mode, sweeping all 2^32 inputs on the SPU.
NAME=spu_sweep_compare
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
