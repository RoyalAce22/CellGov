#!/bin/bash
# Build the spu_carry_reserved_bits microtest: a hardware probe that runs
# addx, sfx, cgx and bgx on a raw SPU with the reserved bits of the RT
# carry input set, and reads back each result.
NAME=spu_carry_reserved_bits
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
