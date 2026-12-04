#!/bin/bash
# Build the spu_estimate_readout microtest: a hardware probe that
# reads the frest and frsqest tables off the SPU.
NAME=spu_estimate_readout
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
