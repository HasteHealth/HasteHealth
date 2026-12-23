//! Evaluation cost of common expression shapes against a Patient with 4, 64 and 1024
//! telecoms: time per evaluation, and heap allocations of one evaluation (the `ALLOCS`
//! lines on stderr, counted with the AST cache warm).
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use haste_fhir_model::r4::generated::resources::Patient;
use haste_fhirpath::FPEngine;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::runtime::Runtime;

struct Counting;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

static SYNTHEA_PATIENT: &str = include_str!("../test_data/synthea_patient.json");

/// The Synthea patient with `telecoms` telecoms, half phone and half email.
fn patient(telecoms: usize) -> Patient {
    let mut patient: serde_json::Value = serde_json::from_str(SYNTHEA_PATIENT).unwrap();
    patient["telecom"] = (0..telecoms)
        .map(|i| {
            serde_json::json!({
                "system": if i % 2 == 0 { "phone" } else { "email" },
                "value": format!("555-{i:06}"),
                "use": "home"
            })
        })
        .collect();
    serde_json::from_str(&patient.to_string()).unwrap()
}

static EXPRESSIONS: &[(&str, &str)] = &[
    ("path", "Patient.name.given"),
    ("where_eq", "Patient.telecom.where(system='phone')"),
    (
        "where_eq_value",
        "Patient.telecom.where(system='phone').value",
    ),
    (
        "exists_ne",
        "Patient.deceased.exists() and Patient.deceased != false",
    ),
    ("descendants", "Patient.descendants()"),
    ("select", "Patient.telecom.select(value)"),
    ("arith", "1 + 2 * (3 - 4) / 5"),
    ("union", "Patient.telecom.value | Patient.name.given"),
    ("union_elements", "Patient.telecom | Patient.name"),
    ("distinct", "Patient.telecom.value.distinct()"),
    ("intersect", "Patient.telecom.value.intersect($this)"),
    (
        "equivalent",
        "Patient.telecom.value ~ Patient.telecom.value",
    ),
];

fn evaluation(c: &mut Criterion) {
    let engine = FPEngine::new();
    let runtime = Runtime::new().unwrap();
    for telecoms in [4, 64, 1024] {
        let patient = patient(telecoms);
        for (name, expression) in EXPRESSIONS {
            // The first evaluation parses the expression into the cache.
            runtime
                .block_on(engine.evaluate(expression, vec![&patient]))
                .unwrap();
            let before = ALLOCS.load(Ordering::Relaxed);
            let result = runtime
                .block_on(engine.evaluate(expression, vec![&patient]))
                .unwrap();
            let allocations = ALLOCS.load(Ordering::Relaxed) - before;
            eprintln!(
                "ALLOCS {name}/{telecoms}: {allocations} allocations, {} results",
                result.values().len()
            );
            drop(result);

            c.bench_with_input(BenchmarkId::new(*name, telecoms), &patient, |b, patient| {
                b.to_async(&runtime)
                    .iter(|| engine.evaluate(expression, vec![patient]));
            });
        }
    }
}

criterion_group!(benches, evaluation);
criterion_main!(benches);
