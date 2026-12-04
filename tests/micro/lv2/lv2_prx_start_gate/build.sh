#!/bin/bash
# Build the lv2_prx_start_gate probe: which check _sys_prx_start_module
# refuses an unknown id with when its option is readable.
NAME=lv2_prx_start_gate
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
