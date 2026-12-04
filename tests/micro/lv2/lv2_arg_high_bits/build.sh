#!/bin/bash
# Build the lv2_arg_high_bits probe: the thread priority calls with a high word in a u32 pointer and an int argument, for whether LV2 masks or refuses it.
NAME=lv2_arg_high_bits
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
