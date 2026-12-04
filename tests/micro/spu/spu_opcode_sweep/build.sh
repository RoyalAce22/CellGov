#!/bin/bash
# Build the spu_opcode_sweep microtest: a hardware probe of the SPU's
# instruction decode, one block per 11-bit opcode prefix, on a raw SPU.
NAME=spu_opcode_sweep
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
