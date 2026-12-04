#!/bin/bash
# Build the spu_lr_event microtest (the PPU stores into a lock line an
# SPU holds a reservation on, and the SPU waits on the reservation lost
# event).
NAME=spu_lr_event
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
