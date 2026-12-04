#!/bin/bash
# Build the lv2_logical_ppe_record probe: the logical PPE id the running
# kernel got from lv1 at boot, read through the CFW's lv2 peek.
NAME=lv2_logical_ppe_record
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
