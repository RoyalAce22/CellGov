#!/bin/bash
# Build the spu_raw_proxy_query microtest: a hardware probe of the MFC
# proxy status registers of a new raw SPU.
NAME=spu_raw_proxy_query
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
