#!/bin/bash
# Build the spu_stop_service_codes probe (a terminated SPU thread group,
# and the event-queue stop-and-signal services).
NAME=spu_stop_service_codes
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
