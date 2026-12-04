#!/bin/bash
# Build the spu_float_truncation microtest: a hardware probe of where
# single-precision arithmetic truncates, top-range overflow and FPSCR
# timing.
NAME=spu_float_truncation
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
