#!/bin/bash
# Build the lv2_error_codes_fs_more probe: the CellError codes the file-system calls give for an
# unmounted device, a cross-device rename, a mode change and the per-process open-file limit.
NAME=lv2_error_codes_fs_more
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
