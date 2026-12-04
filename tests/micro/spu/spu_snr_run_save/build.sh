#!/bin/bash
# Build the spu_snr_run_save probe (what a start loads into an
# unwritten signal register, and whether a write during a run is kept).
NAME=spu_snr_run_save
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
