#!/bin/bash
# Build the spu_decrementer_start microtest: a hardware probe of the
# decrementer value and the Tm event at the start of an SPU thread.
NAME=spu_decrementer_start
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
