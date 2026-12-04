#!/bin/bash
# Build the ppu_vfp_rfi probe: vrfin, vrfiz, vrfip and vrfim
# in both NJ modes. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vfp_rfi
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
