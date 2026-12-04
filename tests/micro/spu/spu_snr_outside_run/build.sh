#!/bin/bash
# Build the spu_snr_outside_run probe (a signal-notification write
# to an SPU thread with no running SPU).
NAME=spu_snr_outside_run
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
