#!/bin/bash
# Build the spu_interrupt_mbox microtest (the PPU writes the inbound
# mailbox of an SPU whose interrupt handler takes the message).
NAME=spu_interrupt_mbox
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
