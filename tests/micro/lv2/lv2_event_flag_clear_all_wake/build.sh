#!/bin/bash
# Build the lv2_event_flag_clear_all_wake probe: an event flag set that wakes a waiter parked with CLEAR_ALL, and what a second waiter parked behind it sees.
NAME=lv2_event_flag_clear_all_wake
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
