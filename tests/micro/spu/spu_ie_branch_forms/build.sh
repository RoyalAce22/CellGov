#!/bin/bash
# Build the spu_ie_branch_forms microtest: a hardware probe that takes
# each indirect branch with D and E both set on a raw SPU and reads back
# the interrupt-enable state after it.
NAME=spu_ie_branch_forms
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
