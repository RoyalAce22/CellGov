#!/bin/bash
# Build the lv2_prx_states_last probe: which call removed a started PRX,
# and what a start report other than 0 and 1 answers.
NAME=lv2_prx_states_last
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
