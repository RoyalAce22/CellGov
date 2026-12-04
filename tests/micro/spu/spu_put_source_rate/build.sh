#!/bin/bash
# Build the spu_put_source_rate microtest: a hardware probe of how soon the
# MFC reads each part of a large put's local-store source.
NAME=spu_put_source_rate
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
