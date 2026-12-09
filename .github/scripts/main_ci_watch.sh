#!/usr/bin/env bash
# Run by main_ci_watch.yml when a watched workflow completes on main.
#
#   failed, first attempt, RERUN=true   rerun the failed jobs and wait for them:
#                                       passing then is recorded as a flake in
#                                       the "Flaky CI on main" issue, failing
#                                       again opens (or adds to) an issue
#   failed otherwise                    open (or add to) the workflow's issue
#   succeeded                           close the workflow's issue, if open
#
# Reads RUN_ID, RUN_ATTEMPT, RUN_URL, CONCLUSION, WORKFLOW, HEAD_SHA,
# TRIGGERING_ACTOR, RERUN and GH_REPO from the environment.
set -euo pipefail

issue_title="CI failing on main: $WORKFLOW"
flaky_title="Flaky CI on main"

# The open issue with exactly this title, if any.
open_issue() {
  gh issue list --state open --search "\"$1\" in:title" --limit 20 \
    --json number,title --jq ".[] | select(.title == \"$1\") | .number" | head -n 1
}

# Comments on the open issue with this title, or opens one.
report() {
  local title=$1 body=$2 number
  number=$(open_issue "$title")
  if [ -n "$number" ]; then
    gh issue comment "$number" --body "$body"
  else
    gh issue create --title "$title" --body "$body"
  fi
}

failed_jobs() {
  gh run view "$RUN_ID" --attempt "$1" --json jobs \
    --jq '.jobs[] | select(.conclusion == "failure" or .conclusion == "timed_out") | "- " + .name'
}

commit="${HEAD_SHA:0:9}"

if [ "$CONCLUSION" = "success" ]; then
  number=$(open_issue "$issue_title")
  if [ -n "$number" ]; then
    gh issue close "$number" --comment "Passes again at $commit: $RUN_URL"
  fi
  exit 0
fi

# A rerun this workflow started is handled by the job that started it, which
# waits for it below.
if [ "$RUN_ATTEMPT" -gt 1 ] && [ "$TRIGGERING_ACTOR" = "github-actions[bot]" ]; then
  echo "Attempt $RUN_ATTEMPT was rerun by this workflow; the job that reran it reports it."
  exit 0
fi

attempt=$RUN_ATTEMPT
if [ "$RUN_ATTEMPT" = "1" ] && [ "$RERUN" = "true" ]; then
  first_failures=$(failed_jobs 1)
  gh run rerun "$RUN_ID" --failed
  # Wait for the second attempt to finish. The job's timeout bounds this.
  while :; do
    sleep 60
    read -r attempt status conclusion < <(
      gh run view "$RUN_ID" --json attempt,status,conclusion \
        --jq '"\(.attempt) \(.status) \(.conclusion)"'
    )
    if [ "$attempt" -ge 2 ] && [ "$status" = "completed" ]; then break; fi
  done

  if [ "$conclusion" = "success" ]; then
    report "$flaky_title" "$(printf '%s failed on main at %s and passed when its failed jobs were rerun: %s\n\nFailed on the first attempt:\n%s' \
      "$WORKFLOW" "$commit" "$RUN_URL" "$first_failures")"
    number=$(open_issue "$issue_title")
    if [ -n "$number" ]; then
      gh issue close "$number" --comment "Passes again at $commit (on a rerun): $RUN_URL"
    fi
    exit 0
  fi
fi

report "$issue_title" "$(printf '%s fails on main at %s (attempt %s): %s\n\nFailed jobs:\n%s\n\nThis issue closes when the workflow next passes on main.' \
  "$WORKFLOW" "$commit" "$attempt" "$RUN_URL" "$(failed_jobs "$attempt")")"
