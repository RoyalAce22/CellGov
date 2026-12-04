#!/bin/bash
# Build the ppu_vmx_gap_edges probe: the VMX cases the earlier vector
# probes left out. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_vmx_gap_edges
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
