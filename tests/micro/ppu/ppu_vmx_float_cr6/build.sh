#!/bin/bash
# Build the ppu_vmx_float_cr6 probe: the vector floating-point record compares.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vmx_float_cr6
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
