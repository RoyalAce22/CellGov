#!/bin/bash
# Build the ppu_lazy_unit_switch_vrsave probe: whether dst, dss and the VRSAVE
# moves run with the vector unit off after the kernel switched the thread out.
NAME=ppu_lazy_unit_switch_vrsave
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
