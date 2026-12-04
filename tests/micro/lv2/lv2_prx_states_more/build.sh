#!/bin/bash
# Build the lv2_prx_states_more probe: the PRX start, stop and unload
# answers the lv2_prx_states capture left open.
NAME=lv2_prx_states_more
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
