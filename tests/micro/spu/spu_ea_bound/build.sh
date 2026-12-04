#!/bin/bash
# Build the spu_ea_bound microtest: a hardware probe of the MFC's answer
# to gets and getllars at high effective addresses, on SPU thread groups
# with an exception event.
NAME=spu_ea_bound
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
