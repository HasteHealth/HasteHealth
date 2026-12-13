#!/usr/bin/env bash
# Fails when backend code outside tests names a FHIR version: a variant of
# `SupportedFHIRVersions`, such as `SupportedFHIRVersions::R4`.
#
# A FHIR version belongs to a project, so code takes it from the request
# context (`ctx.fhir_version`), the access token (`claims.fhir_version`) or
# `project_fhir_version`. Code that names a version instead keeps working
# until a project is served as another one.
#
# Usage: bash .github/scripts/fhir_version_literals.sh
set -euo pipefail

cd "$(dirname "$0")/../../backend"

# The versions, read from the enum as "R4|R5", so one added to it is checked
# from then on.
enum_file=crates/jwt/src/lib.rs
versions=$(awk '
  /^pub enum SupportedFHIRVersions[ \t]*\{/ { inside = 1; next }
  inside && /^\}/ { exit }
  inside && match($0, /^[ \t]*[A-Za-z_][A-Za-z0-9_]*/) {
    name = substr($0, RSTART, RLENGTH)
    sub(/^[ \t]+/, "", name)
    names = names (names ? "|" : "") name
  }
  END { print names }
' "$enum_file")
if [ -z "$versions" ]; then
  echo "No variants of SupportedFHIRVersions found in backend/$enum_file." >&2
  exit 1
fi

# Where a version is named on purpose, as "<lines> <file>". A file must name
# one on exactly that many lines, so an entry cannot outlive the code it
# allows.
#
# - jwt: the enum's own list of versions, the `system` project's version,
#   each version's name in a URL and its release of the model.
# - project.rs: the `Project.fhirVersion` code, mapped each way.
# - pg_search: the Postgres search registry, until there is one per version.
# - search_parameter_resolver.rs: the search for a project's own
#   SearchParameters, which reads by the compiled-in R4 parameters, until
#   there is an index per version.
allowed() {
  cat <<'EOF'
4 crates/jwt/src/lib.rs
2 crates/server/src/fhir_client/middleware/custom_models/project.rs
1 crates/fhir-search/src/pg_search/mod.rs
1 crates/fhir-search/src/elastic_search/search_parameter_resolver.rs
EOF
}

# Each use outside tests, as "<file>:<line>:<code>". Test code is a `tests` or
# `benches` directory, or the item a `#[cfg(test)]` is on: up to its `;`, or
# to the brace that closes it. Braces are counted as written, so one inside a
# string or a comment of a test counts too.
uses() {
  find crates src -name '*.rs' \
    -not -path '*/target/*' -not -path '*/tests/*' -not -path '*/benches/*' -print0 |
    xargs -0 awk -v versions="$versions" '
      function net(line,   opens, closes) {
        opens = gsub(/\{/, "{", line)
        closes = gsub(/\}/, "}", line)
        return opens - closes
      }
      # A whole variant name: R4 is not named by R4B.
      BEGIN { named = "SupportedFHIRVersions::(" versions ")([^A-Za-z0-9_]|$)" }
      FNR == 1 { skip = 0 }
      skip {
        # Further attributes and doc comments come before the item itself.
        if (!opened && $0 ~ /^[ \t]*(#\[|\/\/)/) next
        depth += net($0)
        if ($0 ~ /\{/) opened = 1
        if ((opened && depth <= 0) || (!opened && $0 ~ /;[ \t]*$/)) skip = 0
        next
      }
      /^[ \t]*#\[cfg\(test\)\]/ { skip = 1; opened = 0; depth = 0; next }
      /^[ \t]*\/\// { next }
      $0 ~ named {
        code = $0
        sub(/^[ \t]+/, "", code)
        print FILENAME ":" FNR ":" code
      }
    '
}

{
  allowed | sed 's/^/allowed /'
  uses | sed 's/^/use /'
} | awk '
  $1 == "allowed" { want[$3] = $2; found[$3] = 0; next }
  {
    use = substr($0, 5)
    file = use
    sub(/:.*/, "", file)
    found[file]++
    lines[file] = lines[file] "  " use "\n"
  }
  END {
    for (file in found) {
      if (found[file] != want[file] + 0) {
        failed = 1
        printf "%s names a FHIR version on %d line(s) outside tests, and %d are allowed:\n%s", \
          file, found[file], want[file] + 0, lines[file]
      }
    }
    if (failed) {
      print ""
      print "Take the version from the project: ctx.fhir_version, claims.fhir_version or"
      print "project_fhir_version. If a use was removed, or one of the listed files has to"
      print "name a new version, change its count in .github/scripts/fhir_version_literals.sh."
    }
    exit failed
  }
'

echo "No code outside tests names a FHIR version."
