//! Extensions on a resource dense in them: a Questionnaire whose items each
//! carry two. `release_own` holds values of a type each FHIR release defines
//! its own way (`Expression`), `shared` values of a type every release shares
//! (`Coding`).

use std::fmt::Write;
use std::hint::black_box;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use haste_fhir_model::r4::generated::resources::Questionnaire;

const ITEMS: usize = 200;

/// A Questionnaire of `ITEMS` items, each with two extensions holding `value`.
fn questionnaire(value: &str) -> String {
    let mut json = String::from(r#"{"resourceType":"Questionnaire","status":"active","item":["#);

    for item in 0..ITEMS {
        if item > 0 {
            json.push(',');
        }
        write!(
            json,
            r#"{{"linkId":"{item}","type":"string","extension":[{{"url":"http://example.org/calculated",{value}}},{{"url":"http://example.org/enable-when",{value}}}]}}"#
        )
        .expect("writing to a String");
    }

    json.push_str("]}");
    json
}

fn extension_values(c: &mut Criterion) {
    let fixtures = [
        (
            "release_own",
            questionnaire(
                r#""valueExpression":{"language":"text/fhirpath","expression":"%resource.item.where(linkId='a').answer.value"}"#,
            ),
        ),
        (
            "shared",
            questionnaire(
                r#""valueCoding":{"system":"http://example.org/codes","code":"%resource.item.where(linkId='a').answer.value"}"#,
            ),
        ),
    ];

    for (name, json) in &fixtures {
        let questionnaire: Questionnaire =
            serde_json::from_str(json).expect("the fixture is a Questionnaire");

        c.bench_function(&format!("extension_values/{name}/deserialize"), |b| {
            b.iter(|| serde_json::from_str::<Questionnaire>(black_box(json)).unwrap());
        });
        c.bench_function(&format!("extension_values/{name}/serialize"), |b| {
            b.iter(|| serde_json::to_string(black_box(&questionnaire)).unwrap());
        });
        c.bench_function(&format!("extension_values/{name}/clone"), |b| {
            b.iter_batched(
                || (),
                |()| black_box(&questionnaire).clone(),
                BatchSize::SmallInput,
            );
        });
        c.bench_function(&format!("extension_values/{name}/drop"), |b| {
            b.iter_batched(|| questionnaire.clone(), drop, BatchSize::SmallInput);
        });
    }
}

criterion_group!(benches, extension_values);
criterion_main!(benches);
