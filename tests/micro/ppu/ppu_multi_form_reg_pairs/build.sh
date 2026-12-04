#!/bin/bash
# Build the ppu_multi_form_reg_pairs probe: the registers, CR and LR an
# rldicr then oris, and an or then or, bc or bctrl leave.
NAME=ppu_multi_form_reg_pairs
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
