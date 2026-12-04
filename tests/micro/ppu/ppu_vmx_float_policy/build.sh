#!/bin/bash
# Build the ppu_vmx_float_policy probe: the vector float policy cases
# and the SAT they leave. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vmx_float_policy
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
