#!/bin/bash
# Build the spu_raw_mailbox_events microtest: a hardware probe of the Le,
# Me and A events on a raw SPU whose outbound mailboxes the PPU drains.
NAME=spu_raw_mailbox_events
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
