#!/bin/bash
# Build the lv1_problem_state_sc probe: five sc 1 calls from a game thread in problem state, past the end of lv1's hypercall table and to entries that are not problem-state callable.
NAME=lv1_problem_state_sc
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
