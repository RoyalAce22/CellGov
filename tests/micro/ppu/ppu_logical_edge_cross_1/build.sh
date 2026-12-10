#!/bin/bash
# Build the ppu_logical_edge_cross_1 probe: the fixed-point logical,
# count-leading-zeros and sign-extend instructions: and, and., andc,
# andc., andi., andis., cntlzd, cntlzd., cntlzw, cntlzw., eqv, eqv.,
# extsb, extsb., extsh, extsh., extsw, extsw., nand and nand.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_logical_edge_cross_1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
