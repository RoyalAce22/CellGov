#!/bin/bash
# Build the spu_raw_status_halt microtest: a hardware probe that reads
# SPU_Status of a raw SPU that halts after a stop with a code.
NAME=spu_raw_status_halt
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
