#!/bin/bash
# Build the ppu_lazy_unit_switch probe: whether a thread's first floating-point
# or vector instruction after the kernel switched it out costs an interrupt.
NAME=ppu_lazy_unit_switch
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
