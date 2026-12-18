#!/usr/bin/env bash
# Prints one Markdown row per job of a workflow run: its result, and for a
# job that is not green, the class of its failure. The class comes from the
# jobs API's step conclusions and timestamps, never from log text:
#
#   infrastructure  timed out, cancelled by hand, or failed in a setup,
#                   cache, upload or post step
#   test            a `repository tests ...` step (or a step named
#                   `cargo test ...` / `cargo nextest ...`) failed
#   compile/lint    any other `repository ...` or `cargo ...` step, or
#                   a `Validate workflow ...` step, failed
#   superseded      cancelled, on a ref where a newer run cancels an older
#                   one, no more than 5 minutes after the first newer run
#                   of the same workflow, branch and event was created
#   running         not finished when this script read it
#
# The step names are the interface: a new check step in a workflow is
# named `repository <group>` so this script classes its failure.
#
# A timed-out job, a job cancelled by hand and a superseded one all end
# `cancelled`. A newer run cancels the older one when it is created, and
# the cancelled job ends seconds later: 4 to 13 s for the jobs of run
# 35499362189 (2026-09-20). A job that ends more than 5 minutes after that
# creation ended for another reason, so it is not `superseded`. A newer run
# of another event is in another concurrency group and cancels nothing.
# A timeout and a cancel by hand share `infrastructure`; the minutes column
# tells them apart, since a timeout runs to the job's `timeout-minutes`.
# Where a newer run cancels nothing (the caller says so), every cancel is
# `infrastructure`.
#
# usage: ci_verdict.sh <owner/repo> <run id> [attempt] [job name to skip]
#                      [true|false: a newer run cancels this one (default true)]
# Needs `jq`, and `gh` authenticated with `actions: read` on the repository.

set -euo pipefail

usage='usage: ci_verdict.sh <owner/repo> <run id> [attempt] [job name to skip] [true|false: a newer run cancels this one]'
repo=${1:?$usage}
run=${2:?$usage}
attempt=${3:-1}
skip=${4:-}
cancels=${5:-true}

# Shell values reach jq only through --arg, and the API only as -f fields,
# which gh encodes; no value is pasted into a jq program or a query string.
run_fields=$(gh api "repos/$repo/actions/runs/$run" \
    | jq -r '[.workflow_id, .created_at, .head_branch, .event] | @tsv')
IFS=$'\t' read -r workflow created branch event <<<"$run_fields"

# The earliest run of this workflow on this branch and event created after
# this one; empty when there is none. Timestamps are ISO 8601 in UTC, so
# string order is time order.
newer=
[ "$cancels" = true ] && newer=$(gh api -X GET "repos/$repo/actions/workflows/$workflow/runs" \
        -f branch="$branch" -f event="$event" -f per_page=100 \
    | jq -r --arg run "$run" --arg created "$created" '
        [.workflow_runs[] | select((.id | tostring) != $run and .created_at > $created) | .created_at]
        | min // ""')

printf '| job | result | class | first step not green | minutes |\n'
printf '|---|---|---|---|---|\n'
gh api "repos/$repo/actions/runs/$run/attempts/$attempt/jobs?per_page=100" \
    | jq -r --arg skip "$skip" --arg newer "$newer" '
    .jobs[] | select(.name != $skip) |
    (first(.steps[]? | select(.conclusion == "failure" or .conclusion == "cancelled" or .conclusion == "timed_out")) // {name: ""}) as $bad |
    (if .conclusion == null then "running"
     elif .conclusion == "success" or .conclusion == "skipped" or .conclusion == "neutral" then "-"
     elif .conclusion == "cancelled" and $newer != "" and .completed_at >= $newer and (.completed_at | fromdate) - ($newer | fromdate) <= 300 then "superseded"
     elif .conclusion == "failure" and ($bad.name | test("^(repository tests|cargo test|cargo nextest)")) then "test"
     elif .conclusion == "failure" and ($bad.name | test("^(repository |cargo |Validate workflow)")) then "compile/lint"
     else "infrastructure" end) as $class |
    (if .started_at and .completed_at then (((.completed_at | fromdate) - (.started_at | fromdate)) / 60 * 10 | floor / 10 | tostring) else "" end) as $minutes |
    "| \(.name) | \(.conclusion // .status) | \($class) | \($bad.name) | \($minutes) |"
'
