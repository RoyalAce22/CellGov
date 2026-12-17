#!/bin/bash
# Build the ppu_issue_store_class_flush_count probe: whether a class pair
# of store misses right after its flush's sync still runs fast when more
# than eight dcbf, a third dcbf of the class, or an lwsync stand in the way.
NAME=ppu_issue_store_class_flush_count
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
