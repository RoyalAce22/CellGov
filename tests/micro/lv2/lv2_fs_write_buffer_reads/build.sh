#!/bin/bash
# Build the lv2_fs_write_buffer_reads probe: when a file write to the
# hard disk reads the caller's buffer.
NAME=lv2_fs_write_buffer_reads
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
