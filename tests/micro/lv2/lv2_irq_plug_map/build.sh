#!/bin/bash
# Build the lv2_irq_plug_map probe: the IRQ plugs the
# running kernel connected with lv1, read through the CFW's lv2 peek.
NAME=lv2_irq_plug_map
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
