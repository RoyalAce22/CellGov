#!/bin/bash
# Build the spu_mfc_sdcrz_edges microtest: a hardware probe of an SPU
# sdcrz (set data cache range to zero) whose size is not a multiple of
# 16 bytes, or that is smaller than one 128-byte block at an address on
# an unmapped page or past the effective-address limit.
NAME=spu_mfc_sdcrz_edges
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
