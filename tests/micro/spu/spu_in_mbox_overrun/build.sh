#!/bin/bash
# Build the spu_in_mbox_overrun microtest (the PPU writes five messages
# into one SPU's four-entry inbound mailbox).
NAME=spu_in_mbox_overrun
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
