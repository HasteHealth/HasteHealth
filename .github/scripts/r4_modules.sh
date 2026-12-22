#!/usr/bin/env bash
# Fails when backend code outside an `r4` module, the model and tests names
# R4's own code: a path into `haste_fhir_model::r4` or
# `haste_fhir_generated_ops::r4`, the `Resource::R4` variant, or `as_r4`,
# `as_r4_mut` or `into_r4`.
#
# What every FHIR release defines the same way is shared, and code that serves
# every release names it by its shared path (`haste_fhir_model::types`,
# `haste_fhir_model::shared::generated::resources`) or reads it through a view
# (`haste_fhir_model::views`). What only R4 has lives in a module named `r4`
# (a file `r4.rs`, or a directory `r4/`), which code reaches by the project's
# release. So the next release is added beside it, and code that names R4
# elsewhere keeps working until a project is served as another release.
#
# Usage: bash .github/scripts/r4_modules.sh
set -euo pipefail

cd "$(dirname "$0")/../../backend"

# Where R4 is named on purpose outside an `r4` module, as "<lines> <file>". A
# file must name it on exactly that many lines, so an entry cannot outlive the
# code it allows. Nothing does today.
allowed() {
  cat <<'ALLOWED'
ALLOWED
}

# Each use outside tests, as "<file>:<line>:<code>". Left out: the model and
# the generator that writes it, with what the generator writes elsewhere; an
# `r4` module; and tests. Test code is a `tests` or `benches` directory, a
# test module's own file (`tests.rs`, `proptests.rs`, `spec_tests.rs`), or
# the item a `#[cfg(test)]` is on: up to its `;`, or to the brace that closes
# it. Braces are counted as written, so one inside a string or a comment of a
# test counts too. A `use` of either crate is read whole, as it may name `r4`
# inside braces on a later line.
uses() {
  find crates src -name '*.rs' \
    -not -path '*/target/*' -not -path '*/tests/*' -not -path '*/benches/*' \
    -not -name '*tests.rs' \
    -not -path 'crates/fhir-model/*' -not -path 'crates/codegen/*' \
    -not -path '*/generated/*' -not -name 'generated.rs' \
    -not -path '*/r4/*' -not -name 'r4.rs' -print0 |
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
      !importing && /^[ \t]*(pub(\([a-z]+\))?[ \t]+)?use[ \t]+haste_fhir_(model|generated_ops)::/ {
        importing = 1; statement = ""; first = $0; at = FNR
      }
      importing {
        statement = statement " " $0
        if ($0 ~ /;[ \t]*$/) {
          importing = 0
          if (statement ~ /(::|[{,[:space:]])r4::/) report(at, first)
        }
        next
      }
      /haste_fhir_(model|generated_ops)::r4([^A-Za-z0-9_]|$)/ ||
      /(^|[^A-Za-z0-9_])Resource::R4([^A-Za-z0-9_]|$)/ ||
      /(\.|::)(as_r4|as_r4_mut|into_r4)([^A-Za-z0-9_]|$)/ { report(FNR, $0) }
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
        printf "%s names R4'"'"'s own code on %d line(s) outside an r4 module, and %d are allowed:\n%s", \
          file, found[file], want[file] + 0, lines[file]
      }
    }
    if (failed) {
      print ""
      print "Name what every release shares by its shared path (haste_fhir_model::types,"
      print "haste_fhir_model::shared::generated::resources), read a resource of any release"
      print "through haste_fhir_model::views, and put what only R4 has in a module named r4,"
      print "reached by the project'"'"'s release. If a use was removed, change the file'"'"'s"
      print "count in .github/scripts/r4_modules.sh."
    }
    exit failed
  }
'

echo "No code outside the model, r4 modules and tests names R4's own code."
