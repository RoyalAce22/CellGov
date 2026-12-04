#!/bin/bash
# Build the ppu_vmul_add_sum probe: the integer vector multiply-add and
# multiply-sum instructions and their SAT. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vmul_add_sum
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
