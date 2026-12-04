#!/bin/bash
# Build the lv2_irq_state_bitmaps probe: the interrupt state bitmaps the
# running kernel registered with lv1, read through the CFW's lv2 peek.
NAME=lv2_irq_state_bitmaps
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
