#!/bin/bash
# Build the spu_intr_mbox_to_event_queue microtest (an SPU thread sends
# and throws user events through its outbound interrupt mailbox).
NAME=spu_intr_mbox_to_event_queue
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
