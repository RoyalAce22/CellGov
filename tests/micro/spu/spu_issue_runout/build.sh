#!/bin/bash
# Build the spu_issue_runout microtest: a hardware probe that times ten
# SPU loops with the decrementer on a raw SPU, to find whether loads,
# stores and DMA that hold the local store delay instruction fetch.
NAME=spu_issue_runout
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
