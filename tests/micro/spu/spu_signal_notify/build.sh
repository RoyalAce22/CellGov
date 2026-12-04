#!/bin/bash
# Build the spu_signal_notify microtest (the PPU writes both of one
# SPU's signal-notification registers in both signal modes).
NAME=spu_signal_notify
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
