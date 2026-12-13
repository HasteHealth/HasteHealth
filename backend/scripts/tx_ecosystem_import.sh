#!/usr/bin/env bash
# Imports the HL7 terminology ecosystem tests (CC0,
# https://github.com/HL7/fhir-tx-ecosystem-ig) at the commit pinned below into
# backend/testdata/tx-ecosystem, where they are checked in: the files the
# modes enabled in crates/fhir-terminology/tests/tx_ecosystem.rs (MODES) need,
# byte for byte, with MANIFEST.sha256 and SOURCE.md. A file no mode needs any
# more is removed.
#
# From backend/:  bash scripts/tx_ecosystem_import.sh
#
# To move to a newer suite, change COMMIT and run this. To run more modes,
# change MODES and run this. Then rewrite the baseline:
#   TX_ECOSYSTEM_UPDATE=1 cargo test -p haste-fhir-terminology --test tx_ecosystem
set -euo pipefail

REPOSITORY=https://github.com/HL7/fhir-tx-ecosystem-ig
COMMIT=ec0753001bf752cdcf4cbfe5a52f1beb8eb4b5c7

backend="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
checkout="$work/checkout"
mkdir "$checkout"

git -C "$checkout" init --quiet
# Files are checked out as the commit stores them: no line-ending conversion,
# whatever this machine's git configuration or the repository's attributes say.
git -C "$checkout" config core.autocrlf false
printf '* -text -filter -ident\n' > "$checkout/.git/info/attributes"
git -C "$checkout" remote add origin "$REPOSITORY.git"
git -C "$checkout" sparse-checkout set tests
git -C "$checkout" fetch --quiet --depth 1 origin "$COMMIT"
git -C "$checkout" -c advice.detachedHead=false checkout --quiet FETCH_HEAD

if [ "$(git -C "$checkout" rev-parse HEAD)" != "$COMMIT" ]; then
  echo "tx-ecosystem: the checkout is not at $COMMIT" >&2
  exit 1
fi
# Every file about to be read is the blob the commit holds.
git -C "$checkout" -c core.quotePath=false ls-files -s -- tests LICENSE.txt | cut -f1 | cut -d' ' -f2 > "$work/stored"
git -C "$checkout" -c core.quotePath=false ls-files -- tests LICENSE.txt \
  | (cd "$checkout" && git hash-object --no-filters --stdin-paths) > "$work/read"
if ! cmp -s "$work/stored" "$work/read"; then
  echo "tx-ecosystem: the checkout differs from the files of $COMMIT" >&2
  exit 1
fi

# The runner knows which files its modes need, so it does the copying.
cd "$backend"
TX_ECOSYSTEM_SOURCE="$checkout" TX_ECOSYSTEM_REPOSITORY="$REPOSITORY" TX_ECOSYSTEM_COMMIT="$COMMIT" \
  cargo test --quiet -p haste-fhir-terminology --test tx_ecosystem -- --ignored --exact import
