#!/bin/bash
# Build the ppu_int_misaligned probe: the integer loads and stores at
# misaligned addresses. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_int_misaligned
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
