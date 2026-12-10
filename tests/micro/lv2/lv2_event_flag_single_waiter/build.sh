#!/bin/bash
# Build the lv2_event_flag_single_waiter probe: a second thread's wait
# on an event flag created single-waiter, beside a multiple-waiter
# control.
NAME=lv2_event_flag_single_waiter
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
