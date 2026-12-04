#!/bin/bash
# Build the spu_mailbox_events microtest: a hardware probe of whether the
# Le and Me events follow the outbound mailbox counts.
NAME=spu_mailbox_events
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
