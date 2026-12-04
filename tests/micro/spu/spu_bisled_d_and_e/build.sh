#!/bin/bash
# Build the spu_bisled_d_and_e microtest: a hardware probe that takes
# bisled with D and E both set on a raw SPU, with the external condition
# holding and failing, and reads back the interrupt-enable state, the
# link register and the path after it.
NAME=spu_bisled_d_and_e
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
