//! Guards against changing an artifact or a generator and forgetting to
//! regenerate: what the generators produce from the manifest in `backend/Cargo.toml` must
//! match the generated files that are checked in.

use std::path::Path;

use haste_codegen::release::{Generator, Manifest};

fn assert_up_to_date(generator: Generator, command: &str) {
    let manifest = Manifest::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml"))
        .expect("the releases manifest loads");

    let stale: Vec<_> = manifest
        .generate(generator, None)
        .expect("generation succeeds")
        .into_iter()
        .filter(|output| {
            std::fs::read_to_string(&output.path).ok().as_ref() != Some(&output.contents)
        })
        .map(|output| output.path.display().to_string())
        .collect();

    assert!(
        stale.is_empty(),
        "generated files are out of date, run `{command}` from backend/: {stale:#?}"
    );
}

#[test]
fn the_model_is_up_to_date() {
    assert_up_to_date(Generator::Types { level: None }, "cargo codegen types");
}

#[test]
fn the_operation_bindings_are_up_to_date() {
    assert_up_to_date(Generator::Operations, "cargo codegen operations");
}

#[test]
fn the_search_parameter_cardinality_table_is_up_to_date() {
    assert_up_to_date(
        Generator::SearchParamCardinality,
        "cargo codegen search-param-cardinality",
    );
}
