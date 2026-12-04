#!/bin/bash
# Build the lv1_sc_unit_use probe: sc 1 with number 74 from a game thread in problem state, after floating-point and vector use, recording r3, r11 and r12 after each.
NAME=lv1_sc_unit_use
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
