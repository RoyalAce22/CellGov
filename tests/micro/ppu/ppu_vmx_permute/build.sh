#!/bin/bash
# Build the ppu_vmx_permute probe: the vector permute, merge, splat, shift and logical instructions.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vmx_permute
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
