#!/bin/bash
# Build the lv2_event_queue_destroy_mode probe: sys_event_queue_destroy
# with mode words other than 0 and FORCE.
NAME=lv2_event_queue_destroy_mode
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
