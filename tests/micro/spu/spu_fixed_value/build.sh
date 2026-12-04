#!/bin/bash
# Build the spu_fixed_value microtest.
NAME=spu_fixed_value
# The SPU ELF is loaded at runtime via sysSpuImageOpenELF rather
# than embedded, which avoids RPCS3's block analyzer misreading
# SPU data as PPU instructions.
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
