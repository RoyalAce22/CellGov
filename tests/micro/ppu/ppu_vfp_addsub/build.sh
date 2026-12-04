#!/bin/bash
# Build the ppu_vfp_addsub probe: vaddfp and vsubfp
# in both NJ modes. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vfp_addsub
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
