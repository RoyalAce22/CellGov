#!/bin/bash
# Build the spu_convert_sweep microtest: a hardware probe of the four
# conversions at every I8 value over 4096 inputs.
NAME=spu_convert_sweep
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
