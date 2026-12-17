#!/bin/bash
# Build the ppu_issue_store_class_sep probe: the ppu_issue_store_class_queue
# loops with nothing, one or two mftb, or four nops between the flush's
# sync and the stores.
NAME=ppu_issue_store_class_sep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
