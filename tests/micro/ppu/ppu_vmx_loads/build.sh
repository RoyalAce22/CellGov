#!/bin/bash
# Build the ppu_vmx_loads probe: the vector loads at each address in a quadword.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vmx_loads
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
