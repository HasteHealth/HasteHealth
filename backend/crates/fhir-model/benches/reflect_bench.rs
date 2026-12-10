//! Walks a parsed resource through `MetaValue`, as the transaction reference
//! rewrite (`collect_references`) and FHIRPath `children()`/`descendants()` do.
use criterion::{Criterion, criterion_group, criterion_main};
use haste_fhir_model::r4::generated::{resources::Bundle, types::Reference};
use haste_reflect::MetaValue;
use std::hint::black_box;

/// The traversal in `server/src/fhir_client/batch_transaction_processing.rs`.
fn collect_references<'a>(value: &'a dyn MetaValue, out: &mut Vec<&'a Reference>) {
    for field in value.fields() {
        let Some(child_field) = value.get_field(field) else {
            continue;
        };
        for child in child_field.flatten() {
            if let Some(reference) = child.as_any().downcast_ref::<Reference>() {
                out.push(reference);
            }
            collect_references(child, out);
        }
    }
}

/// `children_of` in `fhirpath/src/lib.rs`, repeated to a fixpoint like `descendants()`.
fn descendants(start: &dyn MetaValue) -> usize {
    let mut frontier: Vec<&dyn MetaValue> = vec![start];
    let mut total = 0;
    while !frontier.is_empty() {
        frontier = frontier
            .iter()
            .flat_map(|value| {
                value
                    .fields()
                    .iter()
                    .filter_map(|f| value.get_field(f).map(MetaValue::flatten))
                    .flatten()
                    .collect::<Vec<_>>()
            })
            .collect();
        total += frontier.len();
    }
    total
}

fn reflect_walk(c: &mut Criterion) {
    let bundle: Bundle =
        serde_json::from_str(include_str!("./fixtures/synthea_transaction_bundle.json")).unwrap();

    c.bench_function("reflect collect_references bundle", |b| {
        b.iter(|| {
            let mut out = Vec::with_capacity(4096);
            collect_references(black_box(&bundle), &mut out);
            out.len()
        });
    });
    c.bench_function("reflect descendants bundle", |b| {
        b.iter(|| descendants(black_box(&bundle)));
    });
}

criterion_group!(benches, reflect_walk);
criterion_main!(benches);
