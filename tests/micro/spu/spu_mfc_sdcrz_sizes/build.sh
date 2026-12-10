#!/bin/bash
# Build the spu_mfc_sdcrz_sizes microtest: a hardware probe of which
# bytes an SPU sdcrz (set data cache range to zero) zeroes for each
# address offset and size, in a writable buffer of the program's
# uninitialized data.
NAME=spu_mfc_sdcrz_sizes
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
