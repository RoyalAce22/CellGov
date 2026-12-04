#!/bin/bash
# Build the elf_no_process_param probe: elf_process_param linked without
# the process-param record, for the SDK version LV2 answers without it.
NAME=elf_no_process_param
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
