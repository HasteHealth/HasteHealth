#!/bin/bash
# Migrates the configured PG search database (haste.toml or HASTE_SEARCH.*),
# then writes a new migration creating whatever the search schema needs that
# the database still lacks; nothing when it lacks nothing. Run after anything
# that changes the search parameters or their cardinality (e.g.
# `cargo codegen search-param-cardinality`), then rebuild. Each release's
# tables are written.
cargo run generate search-migration -d ./crates/migrations/sql/search "$@"
