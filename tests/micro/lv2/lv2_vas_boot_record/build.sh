#!/bin/bash
# Build the lv2_vas_boot_record probe: the virtual address space the
# running kernel got from lv1 at boot, read through the CFW's lv2 peek.
NAME=lv2_vas_boot_record
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
