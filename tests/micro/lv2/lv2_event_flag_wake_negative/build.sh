#!/bin/bash
# Build the lv2_event_flag_wake_negative probe: where a priority event flag ranks a parked waiter whose thread priority is negative.
NAME=lv2_event_flag_wake_negative
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
