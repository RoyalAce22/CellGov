#!/bin/bash
# Build the spu_issue_fetch microtest: a hardware probe that times
# sixteen SPU loops with the decrementer on a raw SPU, to find how long a
# run of loads and stores must be before inline prefetch runs out.
NAME=spu_issue_fetch
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
