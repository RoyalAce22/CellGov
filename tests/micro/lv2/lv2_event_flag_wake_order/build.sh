#!/bin/bash
# Build the lv2_event_flag_wake_order probe: how an LV2 event flag
# wakes its waiters, hands them bits and cancels them.
NAME=lv2_event_flag_wake_order
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
