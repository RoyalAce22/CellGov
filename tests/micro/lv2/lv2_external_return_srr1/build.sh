#!/bin/bash
# Build the lv2_external_return_srr1 probe: the SRR1 of an external interrupt
# that lv1 raised on the return from a hypercall, read through the CFW's lv2 peek.
NAME=lv2_external_return_srr1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
