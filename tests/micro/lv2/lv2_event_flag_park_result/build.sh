#!/bin/bash
# Build the lv2_event_flag_park_result probe: the result word of an event flag wait while the waiter is parked, read from a second thread.
NAME=lv2_event_flag_park_result
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
