#!/bin/bash
# Build the spu_double_compares microtest: a hardware probe that runs
# each optional double-precision compare on a raw SPU and reads back how
# the SPU stopped.
NAME=spu_double_compares
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
