#!/bin/bash
# Build the spu_issue_timing microtest: a hardware probe that times
# forty-three SPU loops with the decrementer on a raw SPU, one per issue
# rule of the SPU cycle model.
NAME=spu_issue_timing
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
