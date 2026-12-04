#!/bin/bash
# Build the ppu_issue_page_cross_store probe: what a store to a flushed
# line costs before a sync completes, across a page boundary into another
# effective address's real page and on one page.
NAME=ppu_issue_page_cross_store
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
