#!/bin/bash
# Build the spu_raw_decrementer_start microtest: a hardware probe of the
# decrementer and the Tm event at the first run of a new raw SPU.
NAME=spu_raw_decrementer_start
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
