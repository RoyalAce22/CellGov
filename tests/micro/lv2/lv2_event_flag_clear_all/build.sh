#!/bin/bash
# Build the lv2_event_flag_clear_all probe: the event flag CLEAR_ALL wait mode, the mode with both clear bits, and the event flag object count around a create and a destroy.
NAME=lv2_event_flag_clear_all
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
