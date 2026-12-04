#!/bin/bash
# Build the spu_issue_retire microtest: a hardware probe that times five
# SPU loops with the decrementer on a raw SPU, to find whether an
# instruction that would complete with an earlier one on the same
# pipeline stalls.
NAME=spu_issue_retire
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
