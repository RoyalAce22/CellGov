#!/bin/bash
# Build the spu_signal_mbox_edges probe (SPU thread signal and
# configuration check order, and the inbound mailbox write).
NAME=spu_signal_mbox_edges
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
