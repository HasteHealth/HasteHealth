#!/usr/bin/env bash
# Runs a directory of TestScripts with the active CLI profile, from backend/:
#
#   run_testscripts.sh <directory> <report file>
#
# Each TestScript id in <directory>/known-failures.txt, if there is one, is
# passed as `--allow-failure` (`#` starts a comment there). Exits non-zero if
# a TestScript fails that the file does not list; the run warns when a listed
# one passes, so remove it from the file then.
set -euo pipefail

directory=$1
report=$2

allowed=()
if [ -f "$directory/known-failures.txt" ]; then
  while read -r id; do
    allowed+=(--allow-failure "$id")
  done < <(sed -e 's/#.*//' -e 's/[[:space:]]//g' -e '/^$/d' "$directory/known-failures.txt" | sort -u)
fi

# "${allowed[@]+...}": an empty array is unset to bash before 4.4 under `set -u`.
./target/debug/haste-health testscript run -i "$directory" \
  -w 0 --index-wait-ms 30000 ${allowed[@]+"${allowed[@]}"} -o "$report"
