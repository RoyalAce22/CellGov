#!/bin/bash
# Build the spu_event_repeat microtest: a hardware probe of the event
# status count after an enabled event that is still pending.
NAME=spu_event_repeat
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
