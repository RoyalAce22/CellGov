#!/bin/bash
# Build the lv2_process_classes probe: pid and ppid, the object classes
# sys_process_get_number_of_object answers, and the keyed shared-memory
# answers from a game process.
NAME=lv2_process_classes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
