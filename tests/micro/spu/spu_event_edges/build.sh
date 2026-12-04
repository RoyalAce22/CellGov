#!/bin/bash
# Build the spu_event_edges microtest: a hardware probe of whether the
# Qv and Sn events follow the edge of their channel counts.
NAME=spu_event_edges
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
