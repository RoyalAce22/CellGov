#!/bin/bash
# Build the spu_bgx_reserved_bits microtest: a hardware probe that runs
# bgx on a raw SPU with RA equal to RB and the reserved bits of the RT
# borrow input set, and reads back each result.
NAME=spu_bgx_reserved_bits
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
