#!/bin/bash
# Build the lv2_ehci_hcsparams probe: one read of the EHCI
# structural parameters word, through the CFW's lv2 peek.
NAME=lv2_ehci_hcsparams
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
