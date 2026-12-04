#!/bin/bash
# Build the lv1_sc_return_priority probe: eight sc 1 calls from a game thread in problem state, each after one of the priority-changing or forms or none, recording r0 and r3 after each.
NAME=lv1_sc_return_priority
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
