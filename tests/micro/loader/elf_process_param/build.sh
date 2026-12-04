#!/bin/bash
# Build the elf_process_param probe: the process-param record in memory,
# the SDK version LV2 answers for it, and the function descriptors the
# process runs through.
NAME=elf_process_param
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
