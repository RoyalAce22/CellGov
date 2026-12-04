#!/bin/bash
# Build the spu_raw_status microtest: a hardware probe that runs one raw
# SPU to a stop and reads SPU_Status, SPU_NextPC and the interrupt
# status back through the problem-state window.
NAME=spu_raw_status
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
