#!/bin/bash
# Build the lv2_error_codes_fs probe: the CellError codes the file-system calls give under /dev_hdd0/tmp, one call apiece.
NAME=lv2_error_codes_fs
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
