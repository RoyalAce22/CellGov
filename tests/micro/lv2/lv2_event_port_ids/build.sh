#!/bin/bash
# Build the lv2_event_port_ids probe: the port ids that lv1 hypercall 18 gave the
# running kernel, read through the CFW's lv2 peek.
NAME=lv2_event_port_ids
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
