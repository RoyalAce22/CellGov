#!/bin/bash
# Build the lv2_event_flag_wake_ties probe: how a priority event flag orders waiters of equal priority, and whether a parked waiter's priority change moves it.
NAME=lv2_event_flag_wake_ties
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
