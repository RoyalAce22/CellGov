#!/bin/bash
# Build the lv1_sc_unit_events probe: the FP and VXU bits that sc 1 with number 74 returns in r12, before and after an event that may clear them.
NAME=lv1_sc_unit_events
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
