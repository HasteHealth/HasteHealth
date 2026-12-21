#!/usr/bin/env bash
# Usage: rusty_v8_cache.sh <target profile directory>, e.g. backend/target/debug
#
# Run after Swatinem/rust-cache restores the target directory. rust-cache keeps
# only build/, deps/ and .fingerprint/ in each profile directory, but the v8
# crate's build script downloads V8 as a static library to gn_out/obj next to
# them, so a restored cache never has it. Cargo still counts the build script's
# run as current, and when v8 itself recompiles (one of its dependencies was
# rebuilt) rustc fails with "could not find native static library `rusty_v8`".
#
# When the library is missing, forget v8's build state so that Cargo runs the
# build script again, which downloads the library. This rebuilds v8 and the
# crates that depend on it.
set -euo pipefail

profile_dir=$1

if [ -d "$profile_dir/.fingerprint" ] && [ ! -e "$profile_dir/gn_out/obj/librusty_v8.a" ]; then
  echo "No V8 static library in $profile_dir/gn_out; v8's build script will run again."
  rm -rf "$profile_dir"/build/v8-* "$profile_dir"/.fingerprint/v8-*
fi
