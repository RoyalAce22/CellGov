#!/bin/bash
# Build the lv2_event_flag_single_waiter_match probe: a wait on a
# single-waiter event flag that already has a parked waiter, once with
# a pattern the flag does not hold and once with a pattern it holds.
NAME=lv2_event_flag_single_waiter_match
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
