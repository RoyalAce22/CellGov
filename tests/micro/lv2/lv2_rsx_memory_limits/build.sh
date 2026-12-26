#!/bin/bash
# Build the lv2_rsx_memory_limits hardware probe: how much of each GPU
# memory resource sys_rsx_memory_allocate (668) gives a game.
NAME=lv2_rsx_memory_limits
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
