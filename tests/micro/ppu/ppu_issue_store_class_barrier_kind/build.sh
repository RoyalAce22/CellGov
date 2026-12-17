#!/bin/bash
# Build the ppu_issue_store_class_barrier_kind probe: which barrier behind a
# flush of a class pair and another class's line closes the pair's class to
# its stores.
NAME=ppu_issue_store_class_barrier_kind
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
