#!/bin/bash
# Build the spu_raw_status_restart microtest: a hardware probe that reads
# SPU_Status of a raw SPU that runs, or stops with no stop instruction,
# after a stop with a code.
NAME=spu_raw_status_restart
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
