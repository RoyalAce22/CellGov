#!/bin/bash
# Build the spu_channel_direction_sweep microtest: a hardware probe that runs
# every wrong-direction channel instruction on a raw SPU and reads back
# how it stopped and what each read returned.
NAME=spu_channel_direction_sweep
SPU=asm
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
