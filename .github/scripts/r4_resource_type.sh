#!/usr/bin/env bash
# Fails when backend code outside the model and outside tests names R4's own
# `ResourceType`: imports it, or writes it by its path.
#
# Code that serves every FHIR version names a resource type by
# `AnyResourceType`, and reads a name as a type of the project's release with
# `AnyResourceType::parse(release, name)`. R4's `ResourceType` reads any name
# R4 defines whatever the project's version is, so code that names it keeps
# working until a project is served as another version.
#
# Usage: bash .github/scripts/r4_resource_type.sh
set -euo pipefail

cd "$(dirname "$0")/../../backend"

# Where it is named on purpose, as "<uses> <file>". A file must name it exactly
# that many times, so an entry cannot outlive the code it allows.
#
# - repository pg: a stored row is decoded as R4's resource, until rows are
#   decoded by the release of their project.
allowed() {
  cat <<'ALLOWED'
1 crates/repository/src/pg/mod.rs
ALLOWED
}

# Each use outside tests, as "<file>:<line>:<code>": a `use` that imports the
# type from an `r4` path, or the type written after its module (`r4::` or
# `resources::`). The bare word is not looked for: other enums have a variant
# of that name. The model and the generator that writes it are left out, with
# what the generator writes elsewhere. Test code is a `tests` or `benches`
# directory, or the item a `#[cfg(test)]` is on: up to its `;`, or to the brace
# that closes it. Braces are counted as written, so one inside a string or a
# comment of a test counts too.
uses() {
  find crates src -name '*.rs' \
    -not -path '*/target/*' -not -path '*/tests/*' -not -path '*/benches/*' \
    -not -path 'crates/fhir-model/*' -not -path 'crates/codegen/*' \
    -not -path '*/generated/*' -not -name 'generated.rs' -print0 |
    xargs -0 awk '
      function net(line,   opens, closes) {
        opens = gsub(/\{/, "{", line)
        closes = gsub(/\}/, "}", line)
        return opens - closes
      }
      function report(line, text) {
        sub(/^[ \t]+/, "", text)
        print FILENAME ":" line ":" text
      }
      FNR == 1 { skip = 0; importing = 0 }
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
      # A `use` runs to its `;`, over several lines when it lists many names.
      !importing && /^[ \t]*(pub(\([a-z]+\))?[ \t]+)?use[ \t]/ {
        importing = 1; statement = ""; first = $0; at = FNR
      }
      importing {
        statement = statement $0
        if ($0 ~ /;[ \t]*$/) {
          importing = 0
          if (statement ~ /(^|[^A-Za-z0-9_])r4::/ &&
              statement ~ /(^|[^A-Za-z0-9_])ResourceType([^A-Za-z0-9_]|$)/) {
            report(at, first)
          }
        }
        next
      }
      /(^|[^A-Za-z0-9_])(r4|resources)::ResourceType([^A-Za-z0-9_]|$)/ { report(FNR, $0) }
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
        printf "%s names R4'"'"'s ResourceType %d time(s) outside tests, and %d are allowed:\n%s", \
          file, found[file], want[file] + 0, lines[file]
      }
    }
    if (failed) {
      print ""
      print "Name the type by AnyResourceType, and read a name with"
      print "AnyResourceType::parse(release, name). If a use was removed, change the file'"'"'s"
      print "count in .github/scripts/r4_resource_type.sh."
    }
    exit failed
  }
'

echo "No code outside the model and tests names R4's ResourceType."
