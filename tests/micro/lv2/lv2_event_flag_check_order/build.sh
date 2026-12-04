#!/bin/bash
# Build the lv2_event_flag_check_order probe: sys_event_flag_wait and
# sys_event_flag_trywait with a bad id, a bad mode, and both at once.
NAME=lv2_event_flag_check_order
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
