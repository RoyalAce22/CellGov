#!/bin/bash
# Build the lv2_event_flag_mode_high_word probe: sys_event_flag_wait and sys_event_flag_trywait with a high word in the mode register above a valid low word, for whether LV2 decodes the low word or refuses the register.
NAME=lv2_event_flag_mode_high_word
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
