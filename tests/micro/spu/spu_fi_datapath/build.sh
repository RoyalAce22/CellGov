#!/bin/bash
# Build the spu_fi_datapath microtest: a hardware probe of the fi
# datapath, its flags and the estimate sequences built on it.
NAME=spu_fi_datapath
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
