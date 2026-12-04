#!/bin/bash
# Build the ppu_float_edges probe: the acceptance cases for PPU scalar
# floating point. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_float_edges
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
