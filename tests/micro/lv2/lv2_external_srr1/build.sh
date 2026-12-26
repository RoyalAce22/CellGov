#!/bin/bash
# Build the lv2_external_srr1 probe: the SRR1 the running kernel saved at
# its external vector, read through the CFW's lv2 peek.
NAME=lv2_external_srr1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
