#!/bin/bash
# Build the spu_run_control microtest: a hardware probe that runs
# halts, self-modifying stores, interrupt-enable branches and SPR
# accesses on a raw SPU and reads back how it stopped and what ran.
NAME=spu_run_control
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
