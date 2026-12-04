#!/bin/bash
# Build the ppu_vmx_int_edges probe: every vector integer family on one edge table
# and the SAT they leave. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vmx_int_edges
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
