use haste_fhir_client::canonical_resolver::CanonicalResolver;
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::shared::generated::resources::OperationOutcomeIssue;
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_profiling::{FHIRProfileArguments, ValidationLimits, validate_profile_by_url};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

const VITAL_SIGNS: &str = "http://hl7.org/fhir/us/core/StructureDefinition/us-core-vital-signs";
const US_CORE_PATIENT: &str = "http://hl7.org/fhir/us/core/StructureDefinition/us-core-patient";
const RACE: &str = "http://hl7.org/fhir/us/core/StructureDefinition/us-core-race";
const OBSERVATION_CATEGORY: &str = "http://terminology.hl7.org/CodeSystem/observation-category";

/// The US Core `StructureDefinition` resources, keyed by canonical URL.
static US_CORE: LazyLock<HashMap<String, Arc<Resource>>> = LazyLock::new(|| {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../artifacts/r4/hl7.fhir.us.core"
    );
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("StructureDefinition-"))
        })
        .map(|path| {
            let resource: Resource = FHIRRelease::R4
                .parse_any_type(&std::fs::read(path).unwrap())
                .unwrap();
            let Resource::R4(r4::Resource::StructureDefinition(sd)) = &resource else {
                panic!("Expected a StructureDefinition");
            };
            (sd.url.value.clone().unwrap(), Arc::new(resource))
        })
        .collect()
});

struct UsCore;

impl CanonicalResolver for UsCore {
    fn resolve(
        &self,
        _resource_type: AnyResourceType,
        canonical_url: &str,
    ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send {
        std::future::ready(Ok(US_CORE.get(canonical_url).cloned()))
    }
}

/// Validates `resource` against `profile` and returns the issues as JSON.
async fn validate(profile: &str, resource: Value) -> Value {
    let resource: Resource = FHIRRelease::R4.parse_any_type_value(resource).unwrap();
    let outcome = validate_profile_by_url(
        FHIRProfileArguments::new(Arc::new(UsCore)),
        profile,
        &resource,
    )
    .await
    .unwrap();
    serde_json::to_value(&outcome.issue).unwrap()
}

fn category(code: &str) -> Value {
    json!({"coding": [{"system": OBSERVATION_CATEGORY, "code": code}]})
}

fn vital_signs_observation(categories: &[&str]) -> Value {
    json!({
        "resourceType": "Observation",
        "status": "final",
        "category": categories.iter().map(|code| category(code)).collect::<Vec<_>>(),
        "code": {"coding": [{"system": "http://loinc.org", "code": "85354-9"}]},
        "subject": {"reference": "Patient/1"},
        "effectiveDateTime": "2024-01-01"
    })
}

fn race_extension(text: &str) -> Value {
    json!({
        "url": RACE,
        "extension": [{"url": "text", "valueString": text}]
    })
}

fn us_core_patient(extensions: &[Value]) -> Value {
    json!({
        "resourceType": "Patient",
        "extension": extensions,
        "identifier": [{"system": "urn:example", "value": "1"}],
        "name": [{"family": "Smith"}],
        "gender": "female"
    })
}

#[tokio::test]
async fn non_matching_category_leaves_the_required_slice_empty() {
    assert_eq!(
        validate(VITAL_SIGNS, vital_signs_observation(&["laboratory"])).await,
        json!([{
            "severity": "error",
            "code": "value",
            "diagnostics": "Profile: 'us-core-vital-signs' Element: 'Observation.category:VSCat' Minimum number of required values not met expected at least '1', found '0'"
        }])
    );
}

#[tokio::test]
async fn matching_category_fills_the_slice() {
    assert_eq!(
        validate(
            VITAL_SIGNS,
            vital_signs_observation(&["laboratory", "vital-signs", "imaging"])
        )
        .await,
        json!([])
    );
}

#[tokio::test]
async fn two_matching_categories_exceed_the_slice_maximum() {
    assert_eq!(
        validate(
            VITAL_SIGNS,
            vital_signs_observation(&["vital-signs", "laboratory", "vital-signs"])
        )
        .await,
        json!([{
            "severity": "error",
            "code": "value",
            "diagnostics": "Cardinality too high: expected at most '1', found '2'",
            "location": ["/category/0"]
        }])
    );
}

/// The `race` slice's element is typed with the us-core-race profile, so
/// finding its `url` discriminator resolves that profile.
#[tokio::test]
async fn two_race_extensions_exceed_the_profiled_slice_maximum() {
    assert_eq!(
        validate(
            US_CORE_PATIENT,
            us_core_patient(&[
                race_extension("Asian"),
                json!({"url": "http://example.org/other", "valueString": "other"}),
                race_extension("White"),
            ])
        )
        .await,
        json!([{
            "severity": "error",
            "code": "value",
            "diagnostics": "Cardinality too high: expected at most '1', found '2'",
            "location": ["/extension/0"]
        }])
    );
}

/// The compiled profile is cached by the identity of the `StructureDefinition`
/// the resolver hands out, so a replaced profile (a new `Arc`, as a new version
/// in a store would be) is compiled afresh and its constraints apply at once.
#[tokio::test]
async fn a_replaced_profile_is_recompiled() {
    use std::sync::Mutex;

    const URL: &str = "http://example.org/StructureDefinition/identified-patient";

    struct Replaceable(Mutex<Arc<Resource>>);

    impl CanonicalResolver for Replaceable {
        fn resolve(
            &self,
            _resource_type: AnyResourceType,
            _canonical_url: &str,
        ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send
        {
            std::future::ready(Ok(Some(self.0.lock().unwrap().clone())))
        }
    }

    fn profile(identifier_min: u64) -> Arc<Resource> {
        Arc::new(
            FHIRRelease::R4.parse_any_type_value(json!({
                "resourceType": "StructureDefinition",
                "id": "identified-patient",
                "url": URL,
                "name": "IdentifiedPatient",
                "status": "active",
                "kind": "resource",
                "abstract": false,
                "type": "Patient",
                "derivation": "constraint",
                "snapshot": {"element": [
                    {"id": "Patient", "path": "Patient", "min": 0, "max": "*"},
                    {"id": "Patient.identifier", "path": "Patient.identifier", "min": identifier_min, "max": "*", "type": [{"code": "Identifier"}]}
                ]}
            }))
            .unwrap(),
        )
    }

    async fn issues(resolver: &Arc<Replaceable>, patient: &Resource) -> usize {
        validate_profile_by_url(FHIRProfileArguments::new(resolver.clone()), URL, patient)
            .await
            .unwrap()
            .issue
            .len()
    }

    let resolver = Arc::new(Replaceable(Mutex::new(profile(0))));
    let patient: Resource = FHIRRelease::R4
        .parse_any_type_value(json!({"resourceType": "Patient", "name": [{"family": "Smith"}]}))
        .unwrap();
    assert_eq!(issues(&resolver, &patient).await, 0);
    assert_eq!(
        issues(&resolver, &patient).await,
        0,
        "served from the cache"
    );

    *resolver.0.lock().unwrap() = profile(1);
    assert_eq!(
        issues(&resolver, &patient).await,
        1,
        "the replaced profile requires an identifier"
    );
}

/// A resolver over a fixed set of resources keyed by canonical URL, recording
/// the URLs it is asked for.
struct Fixed {
    resources: HashMap<String, Arc<Resource>>,
    resolved: std::sync::Mutex<Vec<String>>,
}

impl Fixed {
    fn new(resources: impl IntoIterator<Item = Value>) -> Arc<Self> {
        let resources = resources
            .into_iter()
            .map(|value| {
                let url = value["url"].as_str().unwrap().to_string();
                (
                    url,
                    Arc::new(FHIRRelease::R4.parse_any_type_value(value).unwrap()),
                )
            })
            .collect();
        Arc::new(Self {
            resources,
            resolved: std::sync::Mutex::new(Vec::new()),
        })
    }
}

impl CanonicalResolver for Fixed {
    fn resolve(
        &self,
        _resource_type: AnyResourceType,
        canonical_url: &str,
    ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send {
        self.resolved
            .lock()
            .unwrap()
            .push(canonical_url.to_string());
        std::future::ready(Ok(self.resources.get(canonical_url).cloned()))
    }
}

/// The diagnostics of every issue, as the outcome lists them.
fn diagnostics(issues: &[OperationOutcomeIssue]) -> Vec<&str> {
    issues
        .iter()
        .filter_map(|issue| issue.diagnostics.as_deref())
        .filter_map(|text| text.value.as_deref())
        .collect()
}

fn structure_definition(url: &str, type_: &str, elements: &Value) -> Value {
    json!({
        "resourceType": "StructureDefinition",
        "id": url.rsplit('/').next().unwrap(),
        "url": url,
        "name": "Test",
        "status": "active",
        "kind": "resource",
        "abstract": false,
        "type": type_,
        "derivation": "constraint",
        "snapshot": {"element": elements}
    })
}

/// A profile whose root element is typed with the profile itself (as a
/// profile on `Patient.link.other` might be typed with its own Patient
/// profile) applies to a value once; its constraints still hold.
#[tokio::test]
async fn a_profile_typed_with_itself_is_applied_once() {
    const URL: &str = "http://example.org/StructureDefinition/linked-patient";
    let resolver = Fixed::new([structure_definition(
        URL,
        "Patient",
        &json!([
            {"id": "Patient", "path": "Patient", "min": 0, "max": "*",
             "type": [{"code": "Patient", "profile": [URL]}]},
            {"id": "Patient.identifier", "path": "Patient.identifier", "min": 1, "max": "*",
             "type": [{"code": "Identifier"}]}
        ]),
    )]);
    let patient: Resource = FHIRRelease::R4
        .parse_any_type_value(json!({"resourceType": "Patient", "name": [{"family": "Smith"}]}))
        .unwrap();
    let outcome = validate_profile_by_url(FHIRProfileArguments::new(resolver), URL, &patient)
        .await
        .unwrap();
    let diagnostics = diagnostics(&outcome.issue);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(
        diagnostics[0].contains("Patient.identifier"),
        "{diagnostics:?}"
    );
}

/// Two profiles typed with each other at the root are each applied once to
/// the same value, so both sets of constraints hold.
#[tokio::test]
async fn profiles_typed_with_each_other_both_apply() {
    const A: &str = "http://example.org/StructureDefinition/patient-a";
    const B: &str = "http://example.org/StructureDefinition/patient-b";
    let resolver = Fixed::new([
        structure_definition(
            A,
            "Patient",
            &json!([
                {"id": "Patient", "path": "Patient", "min": 0, "max": "*",
                 "type": [{"code": "Patient", "profile": [B]}]},
                {"id": "Patient.identifier", "path": "Patient.identifier", "min": 1, "max": "*",
                 "type": [{"code": "Identifier"}]}
            ]),
        ),
        structure_definition(
            B,
            "Patient",
            &json!([
                {"id": "Patient", "path": "Patient", "min": 0, "max": "*",
                 "type": [{"code": "Patient", "profile": [A]}]},
                {"id": "Patient.gender", "path": "Patient.gender", "min": 1, "max": "1",
                 "type": [{"code": "code"}]}
            ]),
        ),
    ]);
    let patient: Resource = FHIRRelease::R4
        .parse_any_type_value(json!({"resourceType": "Patient", "name": [{"family": "Smith"}]}))
        .unwrap();
    let outcome = validate_profile_by_url(FHIRProfileArguments::new(resolver), A, &patient)
        .await
        .unwrap();
    let diagnostics = diagnostics(&outcome.issue);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert!(diagnostics.iter().any(|d| d.contains("Patient.identifier")));
    assert!(diagnostics.iter().any(|d| d.contains("Patient.gender")));
}

/// A discriminator path that no element answers to is reported as such, also
/// when the search can follow profile links in a cycle at every step.
#[tokio::test]
async fn an_unresolvable_discriminator_path_through_a_profile_cycle_is_an_error() {
    const URL: &str = "http://example.org/StructureDefinition/sliced-patient";
    let resolver = Fixed::new([structure_definition(
        URL,
        "Patient",
        &json!([
            {"id": "Patient", "path": "Patient", "min": 0, "max": "*",
             "type": [{"code": "Patient", "profile": [URL, URL, URL, URL, URL, URL, URL, URL]}]},
            {"id": "Patient.identifier", "path": "Patient.identifier", "min": 0, "max": "*",
             "type": [{"code": "Identifier"}],
             "slicing": {"discriminator": [{"type": "value", "path": "nowhere.at.all"}], "rules": "open"}},
            {"id": "Patient.identifier:x", "path": "Patient.identifier", "sliceName": "x",
             "min": 0, "max": "1", "type": [{"code": "Identifier"}]}
        ]),
    )]);
    let patient: Resource = FHIRRelease::R4
        .parse_any_type_value(json!({"resourceType": "Patient", "identifier": [{"value": "1"}]}))
        .unwrap();
    let started = std::time::Instant::now();
    let error = validate_profile_by_url(FHIRProfileArguments::new(resolver), URL, &patient)
        .await
        .expect_err("the discriminator path has no target");
    assert!(
        error
            .to_string()
            .contains("Failed to find element definition"),
        "{error}"
    );
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}

/// A value set of `codes` that also includes each of `includes` (one include
/// each, so a union).
fn value_set(url: &str, codes: &[&str], includes: &[&str]) -> Value {
    let mut include = vec![json!({
        "system": "http://example.org/codes",
        "concept": codes.iter().map(|code| json!({"code": code})).collect::<Vec<_>>()
    })];
    include.extend(includes.iter().map(|url| json!({"valueSet": [url]})));
    json!({
        "resourceType": "ValueSet",
        "id": url.rsplit('/').next().unwrap(),
        "url": url,
        "status": "active",
        "compose": {"include": include}
    })
}

/// A value set that includes itself, directly or through another, holds the
/// codes of every value set in the cycle and no more; each is read once.
#[tokio::test]
async fn value_sets_that_include_each_other_are_read_once() {
    async fn issues(resolver: &Arc<Fixed>, observation: Resource) -> usize {
        validate_profile_by_url(
            FHIRProfileArguments::new(resolver.clone()),
            URL,
            &observation,
        )
        .await
        .unwrap()
        .issue
        .len()
    }
    const URL: &str = "http://example.org/StructureDefinition/categorised-observation";
    const OUTER: &str = "http://example.org/ValueSet/outer";
    const INNER: &str = "http://example.org/ValueSet/inner";
    let resolver = Fixed::new([
        structure_definition(
            URL,
            "Observation",
            &json!([
                {"id": "Observation", "path": "Observation", "min": 0, "max": "*"},
                {"id": "Observation.category", "path": "Observation.category", "min": 1, "max": "*",
                 "type": [{"code": "CodeableConcept"}],
                 "slicing": {"discriminator": [{"type": "pattern", "path": "$this"}], "rules": "open"}},
                {"id": "Observation.category:bound", "path": "Observation.category", "sliceName": "bound",
                 "min": 1, "max": "1", "type": [{"code": "CodeableConcept"}],
                 "binding": {"strength": "required", "valueSet": OUTER}}
            ]),
        ),
        value_set(OUTER, &["a"], &[INNER, OUTER]),
        value_set(INNER, &["b"], &[OUTER]),
    ]);
    let observation = |code: &str| -> Resource {
        FHIRRelease::R4
            .parse_any_type_value(json!({
                "resourceType": "Observation",
                "status": "final",
                "code": {"text": "x"},
                "category": [{"coding": [{"system": "http://example.org/codes", "code": code}]}]
            }))
            .unwrap()
    };
    assert_eq!(
        issues(&resolver, observation("a")).await,
        0,
        "outer's own code fills the slice"
    );
    assert_eq!(
        issues(&resolver, observation("b")).await,
        0,
        "inner's code, included by outer, fills it"
    );
    assert_eq!(
        issues(&resolver, observation("c")).await,
        1,
        "a code in neither leaves the slice empty"
    );
    // The outer value set is resolved once more than it is read: its resource
    // is the cache key. The inner one is reached only by reading.
    let seen = resolver.resolved.lock().unwrap();
    let reads = |url: &str| seen.iter().filter(|seen| *seen == url).count();
    assert!(reads(OUTER) <= 2, "{seen:?}");
    assert_eq!(reads(INNER), 1, "{seen:?}");
}

/// A Patient profile whose extensions are sliced by `url` into `slices` slices, none
/// of which the extensions [`patient_with_extensions`] gives a Patient are in.
fn sliced_by_url(url: &str, slices: usize) -> Value {
    let mut elements = vec![
        json!({"id": "Patient", "path": "Patient", "min": 0, "max": "*"}),
        json!({"id": "Patient.extension", "path": "Patient.extension", "min": 0, "max": "*",
               "type": [{"code": "Extension"}],
               "slicing": {"discriminator": [{"type": "value", "path": "url"}], "rules": "open"}}),
    ];
    for slice in 0..slices {
        elements.push(json!({"id": format!("Patient.extension:s{slice}"), "path": "Patient.extension",
               "sliceName": format!("s{slice}"), "min": 0, "max": "1", "type": [{"code": "Extension"}]}));
        elements.push(
            json!({"id": format!("Patient.extension:s{slice}.url"), "path": "Patient.extension.url",
               "min": 1, "max": "1", "type": [{"code": "uri"}], "fixedUri": format!("u{slice}")}),
        );
    }
    structure_definition(url, "Patient", &Value::Array(elements))
}

fn patient_with_extensions(extensions: usize) -> Resource {
    let extension = json!({"url": "x", "valueBoolean": true});
    FHIRRelease::R4
        .parse_any_type_value(
            json!({"resourceType": "Patient", "extension": vec![extension; extensions]}),
        )
        .unwrap()
}

/// A Patient profile whose `maritalStatus` must hold `codings` codings, and a Patient
/// holding them in the reverse order.
fn patterned_codings(url: &str, codings: usize) -> (Value, Resource) {
    let coding = |code: usize| json!({"code": code.to_string()});
    let profile = structure_definition(
        url,
        "Patient",
        &json!([
            {"id": "Patient", "path": "Patient", "min": 0, "max": "*"},
            {"id": "Patient.maritalStatus", "path": "Patient.maritalStatus", "min": 0, "max": "1",
             "type": [{"code": "CodeableConcept"}],
             "patternCodeableConcept": {"coding": (0..codings).map(coding).collect::<Vec<_>>()}}
        ]),
    );
    let patient = FHIRRelease::R4
        .parse_any_type_value(json!({
            "resourceType": "Patient",
            "maritalStatus": {"coding": (0..codings).rev().map(coding).collect::<Vec<_>>()}
        }))
        .unwrap();
    (profile, patient)
}

/// The error of a validation that takes more work than one may do.
async fn too_costly(resolver: Arc<Fixed>, url: &str, resource: &Resource) -> bool {
    let started = std::time::Instant::now();
    let result = validate_profile_by_url(FHIRProfileArguments::new(resolver), url, resource).await;
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
    result.is_err_and(|error| {
        error.http_status() == 422
            && error
                .outcome()
                .issue
                .iter()
                .all(|issue| issue.code.as_str() == Some("too-costly"))
    })
}

/// Every value of a sliced element is tried on every slice it is not in, so the work is
/// the product of two sizes: within a validation's budget it is done, and past it the
/// validation is refused.
#[tokio::test]
async fn slices_times_values_past_a_validations_budget_are_too_costly() {
    const URL: &str = "http://example.org/StructureDefinition/sliced-patient";
    let resolver = Fixed::new([sliced_by_url(URL, 10_000)]);

    let outcome = validate_profile_by_url(
        FHIRProfileArguments::new(resolver.clone()),
        URL,
        &patient_with_extensions(100),
    )
    .await
    .unwrap();
    assert!(
        outcome.issue.is_empty(),
        "{:?}",
        diagnostics(&outcome.issue)
    );

    assert!(too_costly(resolver, URL, &patient_with_extensions(10_000)).await);
}

/// Each entry of a pattern's list is looked for among the value's.
#[tokio::test]
async fn pattern_entries_times_values_past_a_validations_budget_are_too_costly() {
    const URL: &str = "http://example.org/StructureDefinition/patterned-patient";
    let (profile, patient) = patterned_codings(URL, 200);
    let outcome = validate_profile_by_url(
        FHIRProfileArguments::new(Fixed::new([profile])),
        URL,
        &patient,
    )
    .await
    .unwrap();
    assert!(
        outcome.issue.is_empty(),
        "{:?}",
        diagnostics(&outcome.issue)
    );

    let (profile, patient) = patterned_codings(URL, 20_000);
    assert!(too_costly(Fixed::new([profile]), URL, &patient).await);
}

/// An issue quotes the pattern its value does not match: all of a short one, and the
/// start of a long one, so an issue is no larger for a larger pattern. The issues of many
/// values still cost a validation its budget.
#[tokio::test]
async fn an_issue_quotes_the_start_of_a_long_pattern() {
    const URL: &str = "http://example.org/StructureDefinition/named-patient";
    let profile = |text: &str| {
        Fixed::new([structure_definition(
            URL,
            "Patient",
            &json!([
                {"id": "Patient", "path": "Patient", "min": 0, "max": "*"},
                {"id": "Patient.name", "path": "Patient.name", "min": 0, "max": "*",
                 "type": [{"code": "HumanName"}], "patternHumanName": {"text": text}}
            ]),
        )])
    };
    let patient = |names: usize| -> Resource {
        FHIRRelease::R4
            .parse_any_type_value(
                json!({"resourceType": "Patient", "name": vec![json!({"text": "other"}); names]}),
            )
            .unwrap()
    };

    let short = validate_profile_by_url(
        FHIRProfileArguments::new(profile("expected")),
        URL,
        &patient(3),
    )
    .await
    .unwrap();
    let quotes = diagnostics(&short.issue);
    assert_eq!(quotes.len(), 3, "{quotes:?}");
    assert!(
        quotes
            .iter()
            .all(|quote| quote.contains(r#""expected""#) && !quote.ends_with('…')),
        "{quotes:?}"
    );

    let long = validate_profile_by_url(
        FHIRProfileArguments::new(profile(&"expected ".repeat(10_000))),
        URL,
        &patient(1_000),
    )
    .await
    .unwrap();
    let quotes = diagnostics(&long.issue);
    assert_eq!(quotes.len(), 1_000);
    assert!(
        quotes
            .iter()
            .all(|quote| quote.len() < 600 && quote.ends_with('…')),
        "{:?}",
        quotes.first()
    );

    // A validation that may cost 100,000 has enough for three issues and not for 1,000.
    let short = profile("expected");
    assert!(within(&short, URL, &patient(3), 100_000).await.is_some());
    assert!(
        within(&short, URL, &patient(1_000), 100_000)
            .await
            .is_none()
    );
}

/// The issues of `resource` against the profile at `url`, at a cost of at most `max_cost`:
/// `None` when that is too little.
async fn within(
    resolver: &Arc<impl CanonicalResolver>,
    url: &str,
    resource: &Resource,
    max_cost: u64,
) -> Option<Value> {
    let arguments =
        FHIRProfileArguments::new(resolver.clone()).with_limits(ValidationLimits { max_cost });
    match validate_profile_by_url(arguments, url, resource).await {
        Ok(outcome) => Some(serde_json::to_value(&outcome.issue).unwrap()),
        Err(error) => {
            let codes: Vec<_> = error
                .outcome()
                .issue
                .iter()
                .map(|issue| issue.code.as_str())
                .collect();
            assert_eq!(codes, [Some("too-costly")], "{error}");
            assert_eq!(error.http_status(), 422);
            None
        }
    }
}

/// Fails unless the validation is refused at every limit below the least that is enough
/// and gives the same issues at every limit from there: a comparison cut short is never
/// taken for its answer. Returns that limit.
async fn refused_or_whole(
    resolver: &Arc<impl CanonicalResolver>,
    url: &str,
    resource: &Resource,
) -> u64 {
    let whole = within(resolver, url, resource, u64::MAX).await.unwrap();
    let mut needed = None;
    for max_cost in 0..100_000 {
        match (within(resolver, url, resource, max_cost).await, needed) {
            (None, None) => {}
            (Some(issues), _) => {
                assert_eq!(issues, whole, "at a cost of {max_cost}");
                needed.get_or_insert(max_cost);
                if needed.is_some_and(|needed| max_cost > needed + 64) {
                    break;
                }
            }
            (None, Some(needed)) => panic!("a budget of {needed} was enough, {max_cost} is not"),
        }
    }
    needed.expect("a cost under 100,000")
}

#[tokio::test]
async fn a_validation_out_of_budget_is_refused_whatever_it_had_found() {
    let us_core = Arc::new(UsCore);
    let parsed =
        |resource: Value| -> Resource { FHIRRelease::R4.parse_any_type_value(resource).unwrap() };
    // No issue, a slice left empty, a slice over its maximum, and slices whose
    // discriminator is in a profile of its own.
    for categories in [
        &["laboratory", "vital-signs", "imaging"][..],
        &["laboratory"],
        &["vital-signs", "laboratory", "vital-signs"],
    ] {
        let observation = parsed(vital_signs_observation(categories));
        assert!(refused_or_whole(&us_core, VITAL_SIGNS, &observation).await > 50);
    }
    let patient = parsed(us_core_patient(&[
        race_extension("Asian"),
        json!({"url": "http://example.org/other", "valueString": "other"}),
        race_extension("White"),
    ]));
    assert!(refused_or_whole(&us_core, US_CORE_PATIENT, &patient).await > 50);

    // A pattern and a fixed value that some values match and some do not, each
    // reported with the text it expected.
    const URL: &str = "http://example.org/StructureDefinition/patterned";
    let patterned = Fixed::new([structure_definition(
        URL,
        "Patient",
        &json!([
            {"id": "Patient", "path": "Patient", "min": 0, "max": "*"},
            {"id": "Patient.name", "path": "Patient.name", "min": 0, "max": "*",
             "type": [{"code": "HumanName"}],
             "patternHumanName": {"given": ["Ann", "Bea"], "family": "Smith"}},
            {"id": "Patient.gender", "path": "Patient.gender", "min": 0, "max": "1",
             "type": [{"code": "code"}], "fixedCode": "female"},
            {"id": "Patient.maritalStatus", "path": "Patient.maritalStatus", "min": 0, "max": "1",
             "type": [{"code": "CodeableConcept"}],
             "patternCodeableConcept": {"coding": [{"code": "M"}, {"system": "urn:s", "code": "S"}]}}
        ]),
    )]);
    let patient = parsed(json!({
        "resourceType": "Patient",
        "gender": "male",
        "name": [
            {"family": "Smith", "given": ["Bea", "Cy", "Ann"]},
            {"family": "Smith", "given": ["Ann"]},
            {"family": "Jones", "given": ["Ann", "Bea"]}
        ],
        "maritalStatus": {"coding": [{"system": "urn:s", "code": "S"}, {"code": "U"}, {"code": "M"}]}
    }));
    let whole = within(&patterned, URL, &patient, u64::MAX).await.unwrap();
    assert_eq!(whole.as_array().unwrap().len(), 3, "{whole}");
    assert!(refused_or_whole(&patterned, URL, &patient).await > 50);
}

/// A Patient profile whose names are sliced by themselves, one slice for each of `fixed`,
/// and a Patient with `names`.
fn names_sliced_by_value(url: &str, fixed: &[Value], names: &[Value]) -> (Arc<Fixed>, Resource) {
    let mut elements = vec![
        json!({"id": "Patient", "path": "Patient", "min": 0, "max": "*"}),
        json!({"id": "Patient.name", "path": "Patient.name", "min": 0, "max": "*",
               "type": [{"code": "HumanName"}],
               "slicing": {"discriminator": [{"type": "value", "path": "$this"}], "rules": "open"}}),
    ];
    for (slice, fixed) in fixed.iter().enumerate() {
        elements.push(
            json!({"id": format!("Patient.name:s{slice}"), "path": "Patient.name",
               "sliceName": format!("s{slice}"), "min": 0, "max": "*",
               "type": [{"code": "HumanName"}], "fixedHumanName": fixed}),
        );
    }
    let patient = FHIRRelease::R4
        .parse_any_type_value(json!({"resourceType": "Patient", "name": names}))
        .unwrap();
    (
        Fixed::new([structure_definition(
            url,
            "Patient",
            &Value::Array(elements),
        )]),
        patient,
    )
}

/// What a comparison reads has a cost, where it reads much to answer little: the
/// lengths of two lists, and text that is the same for long.
#[tokio::test]
async fn what_a_comparison_reads_has_a_cost() {
    const URL: &str = "http://example.org/StructureDefinition/named";
    let given = |count: usize| json!({"given": vec!["a"; count]});
    let text = |last: char| json!({"text": format!("{}{last}", "a".repeat(64_000))});

    for (fixed, names) in [
        // Lists of different lengths differ once both are counted.
        (vec![given(400); 5], vec![given(399); 20]),
        // Texts as long that differ at their end.
        (vec![text('b'); 5], vec![text('c'); 20]),
    ] {
        let (resolver, patient) = names_sliced_by_value(URL, &fixed, &names);
        let whole = within(&resolver, URL, &patient, u64::MAX).await.unwrap();
        assert_eq!(whole, json!([]));
        // A hundred comparisons, of 800 list entries or text costing 1,000 each.
        assert_eq!(within(&resolver, URL, &patient, 20_000).await, None);
        assert_eq!(
            within(&resolver, URL, &patient, 1_000_000).await,
            Some(whole)
        );
    }

    // A pattern reads its text as a fixed value does.
    const PATTERNED: &str = "http://example.org/StructureDefinition/patterned-names";
    let long = "a".repeat(64_000);
    let resolver = Fixed::new([structure_definition(
        PATTERNED,
        "Patient",
        &json!([
            {"id": "Patient", "path": "Patient", "min": 0, "max": "*"},
            {"id": "Patient.name", "path": "Patient.name", "min": 0, "max": "*",
             "type": [{"code": "HumanName"}], "patternHumanName": {"text": format!("{long}b")}}
        ]),
    )]);
    let patient: Resource = FHIRRelease::R4
        .parse_any_type_value(
            json!({"resourceType": "Patient", "name": vec![json!({"text": format!("{long}b")}); 100]}),
        )
        .unwrap();
    assert_eq!(within(&resolver, PATTERNED, &patient, 20_000).await, None);
    assert_eq!(
        within(&resolver, PATTERNED, &patient, 1_000_000).await,
        Some(json!([]))
    );
}

/// What is passed over on the way to an answer has a cost: the types of an element
/// before the one a value has, and the values a discriminator's path goes through.
#[tokio::test]
async fn what_is_passed_over_has_a_cost() {
    // A hundred names, each of the last of 301 types.
    const TYPED: &str = "http://example.org/StructureDefinition/typed";
    let mut types = vec![json!({"code": "string"}); 300];
    types.push(json!({"code": "HumanName"}));
    let resolver = Fixed::new([structure_definition(
        TYPED,
        "Patient",
        &json!([
            {"id": "Patient", "path": "Patient", "min": 0, "max": "*"},
            {"id": "Patient.name", "path": "Patient.name", "min": 0, "max": "*", "type": types}
        ]),
    )]);
    let patient: Resource = FHIRRelease::R4
        .parse_any_type_value(
            json!({"resourceType": "Patient", "name": vec![json!({"family": "Smith"}); 100]}),
        )
        .unwrap();
    assert_eq!(within(&resolver, TYPED, &patient, 10_000).await, None);
    assert_eq!(
        within(&resolver, TYPED, &patient, 1_000_000).await,
        Some(json!([]))
    );

    // Five slices tried on twenty categories of two hundred codings each, none with the
    // code the slices are told apart by.
    const SLICED: &str = "http://example.org/StructureDefinition/categorised";
    let mut elements = vec![
        json!({"id": "Observation", "path": "Observation", "min": 0, "max": "*"}),
        json!({"id": "Observation.category", "path": "Observation.category", "min": 0, "max": "*",
               "type": [{"code": "CodeableConcept"}],
               "slicing": {"discriminator": [{"type": "value", "path": "coding.code"}], "rules": "open"}}),
    ];
    for slice in 0..5 {
        let id = format!("Observation.category:s{slice}");
        elements.push(
            json!({"id": id, "path": "Observation.category", "sliceName": format!("s{slice}"),
               "min": 0, "max": "*", "type": [{"code": "CodeableConcept"}]}),
        );
        elements.push(
            json!({"id": format!("{id}.coding"), "path": "Observation.category.coding",
               "min": 0, "max": "*", "type": [{"code": "Coding"}]}),
        );
        elements.push(
            json!({"id": format!("{id}.coding.code"), "path": "Observation.category.coding.code",
               "min": 0, "max": "1", "type": [{"code": "code"}], "fixedCode": format!("c{slice}")}),
        );
    }
    let resolver = Fixed::new([structure_definition(
        SLICED,
        "Observation",
        &Value::Array(elements),
    )]);
    let category = json!({"coding": vec![json!({"display": "other"}); 200]});
    let observation: Resource = FHIRRelease::R4
        .parse_any_type_value(json!({
            "resourceType": "Observation",
            "status": "final",
            "code": {"text": "x"},
            "category": vec![category; 20]
        }))
        .unwrap();
    assert_eq!(within(&resolver, SLICED, &observation, 10_000).await, None);
    assert_eq!(
        within(&resolver, SLICED, &observation, 1_000_000).await,
        Some(json!([]))
    );
}
