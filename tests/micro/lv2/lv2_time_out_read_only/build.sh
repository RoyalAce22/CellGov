#!/bin/bash
# Build the lv2_time_out_read_only probe: sys_time_get_current_time with
# an output word in the process's read-only data.
NAME=lv2_time_out_read_only
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
