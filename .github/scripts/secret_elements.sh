#!/usr/bin/env bash
# Fails when backend code outside tests names the element a ClientApplication
# or an IdentityProvider holds its secret in (`.secret`), anywhere but in the
# module that is there for it: `haste_repository::secret_elements`.
#
# A secret is not stored in its resource. The resource holds a marker, and
# what the server keeps of the secret is a hash in `client_secret_hash` or a
# ciphertext in `tenant_secret`. Code that reads `.secret` for its value finds
# none in a stored resource; code that finds one, in a write on its way in,
# and keeps or sends it puts a secret where it does not belong. So a secret is
# reached through `secret_elements`, which says what each caller may do with
# it.
#
# Usage: bash .github/scripts/secret_elements.sh
set -euo pipefail

cd "$(dirname "$0")/../../backend"

# Where the element is named on purpose, as "<uses> <file>". A file must name
# it exactly that many times, so an entry cannot outlive the code it allows.
#
# - secret_elements.rs: the accessors everything else calls.
# - the migration step: a field of its own row type, the secret it moves out
#   of a resource stored before the tables.
allowed() {
  cat <<'ALLOWED'
4 crates/repository/src/secret_elements.rs
3 crates/migrations/src/repository/m20261228130000_move_client_and_provider_secrets.rs
ALLOWED
}

# Each use outside tests, as "<file>:<line>:<code>": a field named `secret`
# read or written through a `.`. A method of that name (`.secret(`) is not
# one, and neither is the name inside a string. The model and the generator
# that writes it are left out, with what the generator writes elsewhere. Test
# code is a `tests` or `benches` directory, a file named `tests.rs`, or the
# item a `#[cfg(test)]` is on: up to its `;`, or to the brace that closes it.
# Braces are counted as written, so one inside a string or a comment of a
# test counts too.
uses() {
  find crates src -name '*.rs' \
    -not -path '*/target/*' -not -path '*/tests/*' -not -path '*/benches/*' \
    -not -path 'crates/fhir-model/*' -not -path 'crates/codegen/*' \
    -not -path '*/generated/*' -not -name 'generated.rs' -not -name 'tests.rs' -print0 |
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
      {
        code = $0
        gsub(/"([^"\\]|\\.)*"/, "\"\"", code)
        if (code ~ /\.secret([^A-Za-z0-9_(]|$)/) report(FNR, $0)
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
        printf "%s names a `secret` element %d time(s) outside tests, and %d are allowed:\n%s", \
          file, found[file], want[file] + 0, lines[file]
      }
    }
    if (failed) {
      print ""
      print "Reach the secret of a ClientApplication or an IdentityProvider through"
      print "haste_repository::secret_elements. If the field is another type'"'"'s, or a use"
      print "was removed, change the file'"'"'s count in .github/scripts/secret_elements.sh."
    }
    exit failed
  }
'

echo "No code outside haste_repository::secret_elements and tests names a secret element."
