#!/bin/bash
# Build the lv2_event_flag_answers probe: what the LV2 event flag calls
# answer when they are refused, and the arithmetic of set, clear and get.
NAME=lv2_event_flag_answers
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
