#!/usr/bin/env bash
# Usage: coverage_summary.sh <lcov report>
#
# Run by test_units.yml's coverage job on the unit tests' lcov report, whose
# paths are relative to the repository root. Prints the line coverage, in total
# and per crate (its directory under backend/crates; the root package's
# backend/src is "backend"), as Markdown for the job summary. When
# GITHUB_OUTPUT is set, also writes the totals to it as lines_percent,
# lines_covered and lines_total.
set -euo pipefail

report=$1

# One row per crate with instrumented lines: crate, lines covered, lines found.
rows=$(
  awk -F: '
    /^SF:/ {
      split(substr($0, 4), path, "/")
      crate = (path[1] == "backend" && path[2] == "crates") ? path[3] : path[1]
    }
    /^LH:/ { covered[crate] += $2 }
    /^LF:/ { found[crate] += $2 }
    END {
      for (crate in found)
        if (found[crate] > 0) printf "%s\t%d\t%d\n", crate, covered[crate], found[crate]
    }
  ' "$report" | LC_ALL=C sort
)

if [ -z "$rows" ]; then
  echo "No instrumented lines in $report" >&2
  exit 1
fi

read -r covered total < <(awk -F'\t' '{ c += $2; f += $3 } END { printf "%d %d\n", c, f }' <<<"$rows")
percent=$(awk -v c="$covered" -v f="$total" 'BEGIN { printf "%.1f", 100 * c / f }')

echo "### Unit test line coverage"
echo
echo "**${percent}%** of lines ($covered of $total). Unit tests only: code that only"
echo "the E2E suites exercise counts as uncovered. Tests, benches, build scripts and"
echo "generated code are left out."
echo
echo "| Crate | Lines covered | Coverage |"
echo "| --- | ---: | ---: |"
awk -F'\t' '{ printf "| %s | %d / %d | %.1f%% |\n", $1, $2, $3, 100 * $2 / $3 }' <<<"$rows"

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  {
    echo "lines_percent=$percent"
    echo "lines_covered=$covered"
    echo "lines_total=$total"
  } >>"$GITHUB_OUTPUT"
fi
