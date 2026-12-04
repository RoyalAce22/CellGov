#!/bin/bash
# Build the ppu_int_edges probe: the integer instruction family at its
# edges. ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_int_edges
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
