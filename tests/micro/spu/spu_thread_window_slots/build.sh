#!/bin/bash
# Build the spu_thread_window_slots microtest (four SPU threads of one
# group reaching every slot of the SPU thread window, then the join
# cause and status of three ways a group ends).
NAME=spu_thread_window_slots
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
