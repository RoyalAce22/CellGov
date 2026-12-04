#!/bin/bash
# Build the ppu_vsplat_vsrab probe: vsrab counts, out-of-range splats and vperm index bits
# and the SAT they leave. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vsplat_vsrab
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
