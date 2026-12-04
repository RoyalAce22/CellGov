#!/bin/bash
# Build the lv1_sc_return_registers probe: ten sc 1 calls from a game thread in problem state, past the end of lv1's hypercall table and to entries that are not problem-state callable, recording r0, r11, r12, CR, XER, LR and CTR after each.
NAME=lv1_sc_return_registers
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
