#!/bin/bash
# Build the ppu_vmul_even_odd probe: the eight even and odd vector
# multiplies over operand classes. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vmul_even_odd
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
