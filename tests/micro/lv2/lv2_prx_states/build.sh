#!/bin/bash
# Build the lv2_prx_states probe: what the PRX start, stop and unload
# calls answer for each module state, and how they read the command word.
NAME=lv2_prx_states
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
