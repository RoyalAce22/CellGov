#!/bin/bash
# Build the ppu_logical_extend_sweep probe: the fixed-point logical,
# sign-extension and count-leading-zeros instructions over the
# general-purpose registers. ppu/cases.h is rendered from cases.tsv by
# the cellgov_ppu test console_cases and committed.
NAME=ppu_logical_extend_sweep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
