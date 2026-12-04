#!/bin/bash
# Build the ppu_vfp_madd_tiny probe: vmaddfp and vnmsubfp results
# near 2^-126 in both NJ modes. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vfp_madd_tiny
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
