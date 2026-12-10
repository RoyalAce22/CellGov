#!/bin/bash
# Build the lv2_event_flag_id_high_word probe: sys_event_flag_wait and sys_event_flag_trywait with a high word in the id register above a live flag id, for whether LV2 names the flag by the low word or refuses the register.
NAME=lv2_event_flag_id_high_word
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
