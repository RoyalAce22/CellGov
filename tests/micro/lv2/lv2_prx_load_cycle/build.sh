#!/bin/bash
# Build the lv2_prx_load_cycle probe: what the PRX load, start, stop and
# unload calls answer for a missing path, an out-of-order stop report and
# three exporters of one library.
NAME=lv2_prx_load_cycle
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
