#!/bin/bash
# Build the spu_events microtest: a hardware probe of the SPU events
# and the decrementer.
NAME=spu_events
SPU=c
. "${COMMON:-/src/../common}/build_microtest.sh"
