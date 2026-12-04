#!/bin/bash
# Build the spu_intr_mbox_edges microtest (a user event sent while the
# SPU inbound mailbox holds a message, and to a destroyed queue).
NAME=spu_intr_mbox_edges
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
