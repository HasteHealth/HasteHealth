//! Where the suite runner meets the terminology engine, and the only part of
//! the runner that knows the engine's API: [`invoke`] takes a request as the
//! HL7 runner would send it over HTTP and answers as the server would.
//!
//! The suite is written in FHIR R5 and the engine's types are R4. Nothing is
//! converted: a resource or a request the R4 model refuses is answered as
//! [`Answer::Unreadable`], once an operation asks for it.

use haste_fhir_client::canonical_resolver::CanonicalResolver;
use haste_fhir_generated_ops::generated::{ValueSetExpand, ValueSetValidateCode};
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::r4::generated::resources::{Parameters, ValueSet};
use haste_fhir_model::types::{FHIRBoolean, FHIRString, FHIRUri};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_terminology::{FHIRTerminology, ValueSetSource, client::FHIRCanonicalTerminology};
use serde_json::{Value, json};
use std::{
    cmp::Ordering,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

/// One request of the suite.
pub struct Call<'a> {
    /// The suite's name for the operation: `expand`, `validate-code`,
    /// `cs-validate-code`, `lookup`, `subsumes`, `translate` and so on.
    pub operation: &'a str,
    /// The resources the suite sets up, sent with every one of its requests.
    pub setup: &'a Setup,
    /// The `Parameters` of the request, the test's profile parameters among
    /// them. Its `tx-resource` parameters are further resources.
    pub parameters: &'a Value,
    /// The headers the test sends, `Accept-Language` among them.
    #[expect(dead_code, reason = "the engine takes no header yet")]
    pub headers: &'a [(String, String)],
}

pub enum Answer {
    /// What the server would answer: the operation's result, or an
    /// `OperationOutcome` with an error status.
    Response { status: u16, body: Value },
    /// The engine does not implement the operation.
    Unsupported,
    /// The R4 model refused a resource the operation asked for, or the
    /// request itself.
    Unreadable(String),
}

/// A canonical resource as the suite supplies it, parsed when first resolved.
struct Supplied {
    resource_type: String,
    url: String,
    version: Option<String>,
    json: Value,
    parsed: OnceLock<Result<Arc<Resource>, String>>,
}

impl Supplied {
    fn new(json: Value) -> Self {
        let field = |name: &str| json.get(name).and_then(Value::as_str).map(str::to_string);
        Supplied {
            resource_type: field("resourceType").unwrap_or_default(),
            url: field("url").unwrap_or_default(),
            version: field("version"),
            parsed: OnceLock::new(),
            json,
        }
    }

    fn parsed(&self) -> Result<Arc<Resource>, String> {
        self.parsed
            .get_or_init(|| {
                FHIRRelease::R4
                    .parse_any_type_value(self.json.clone())
                    .map(Arc::new)
                    .map_err(|error| {
                        format!(
                            "{} {}: {error}",
                            self.resource_type,
                            self.json
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or(&self.url)
                        )
                    })
            })
            .clone()
    }
}

/// The resources a suite sets up, shared by its requests.
pub struct Setup(Arc<Vec<Supplied>>);

impl Setup {
    pub fn new(resources: impl IntoIterator<Item = Value>) -> Self {
        Setup(Arc::new(resources.into_iter().map(Supplied::new).collect()))
    }
}

/// Versions by their dot-separated parts, numbers as numbers.
fn version_order(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        let order = match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(a), Some(b)) => match (a.parse::<u64>(), b.parse::<u64>()) {
                (Ok(a), Ok(b)) => a.cmp(&b),
                _ => a.cmp(b),
            },
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// Resolves canonicals among the resources of one request: the ones it
/// carries first, then the suite's.
#[derive(Clone)]
struct Resolver {
    request: Arc<Vec<Supplied>>,
    setup: Arc<Vec<Supplied>>,
    /// The first resource the model refused.
    unreadable: Arc<Mutex<Option<String>>>,
}

impl Resolver {
    /// `url|version` resolves to that version only. A bare `url` resolves to
    /// its latest version, the request's own on a tie.
    fn find(
        &self,
        resource_type: AnyResourceType,
        canonical: &str,
    ) -> Result<Option<Arc<Resource>>, OperationOutcomeError> {
        let (url, version) = match canonical.split_once('|') {
            Some((url, version)) if !version.is_empty() => (url, Some(version)),
            Some((url, _)) => (url, None),
            None => (canonical, None),
        };
        let found = self
            .request
            .iter()
            .chain(self.setup.iter())
            .filter(|supplied| {
                supplied.resource_type == resource_type.as_ref() && supplied.url == url
            })
            .filter(|supplied| {
                version.is_none_or(|version| supplied.version.as_deref() == Some(version))
            })
            .reduce(|latest, supplied| {
                let newer = version_order(
                    supplied.version.as_deref().unwrap_or_default(),
                    latest.version.as_deref().unwrap_or_default(),
                ) == Ordering::Greater;
                if newer { supplied } else { latest }
            });
        found.map(Supplied::parsed).transpose().map_err(|reason| {
            self.unreadable
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert_with(|| reason.clone());
            OperationOutcomeError::fatal(
                haste_fhir_model::terminology::IssueType::invalid(),
                reason,
            )
        })
    }
}

impl CanonicalResolver for Resolver {
    fn resolve(
        &self,
        resource_type: AnyResourceType,
        canonical_url: &str,
    ) -> impl Future<Output = Result<Option<Arc<Resource>>, OperationOutcomeError>> + Send {
        std::future::ready(self.find(resource_type, canonical_url))
    }
}

/// The request's own parameters as the R4 model reads them, and the
/// resources its `tx-resource` parameters carry.
fn read(request: &Value) -> Result<(Parameters, Vec<Supplied>), String> {
    let (resources, parameters): (Vec<_>, Vec<_>) = request
        .get("parameter")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .partition(|parameter| {
            parameter.get("name").and_then(Value::as_str) == Some("tx-resource")
        });
    let parameters = json!({"resourceType": "Parameters", "parameter": parameters});
    serde_json::from_value::<Parameters>(parameters)
        .map(|parameters| {
            let supplied = resources
                .into_iter()
                .filter_map(|parameter| parameter.get("resource").cloned())
                .map(Supplied::new)
                .collect();
            (parameters, supplied)
        })
        .map_err(|error| format!("request: {error}"))
}

thread_local! {
    static RUNTIME: tokio::runtime::Runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a current-thread runtime");
}

/// The value set an operation's `valueSet` and `url` parameters name.
fn value_set(given: Option<ValueSet>, url: Option<FHIRUri>) -> Option<ValueSetSource> {
    ValueSetSource::of(
        given.map(|value_set| r4::Resource::ValueSet(value_set).into()),
        url.and_then(|url| url.value),
    )
}

/// Answers `call` as the server would, without HTTP.
pub fn invoke(call: &Call<'_>) -> Answer {
    if !matches!(call.operation, "expand" | "validate-code") {
        return Answer::Unsupported;
    }
    let (parameters, request) = match read(call.parameters) {
        Ok(read) => read,
        Err(reason) => return Answer::Unreadable(reason),
    };
    let parameters = parameters.parameter.unwrap_or_default();
    let unreadable = Arc::new(Mutex::new(None));
    let resolver = Resolver {
        request: Arc::new(request),
        setup: call.setup.0.clone(),
        unreadable: unreadable.clone(),
    };
    let terminology = FHIRCanonicalTerminology::new();
    let result: Result<r4::Resource, OperationOutcomeError> = RUNTIME.with(|runtime| {
        runtime.block_on(async {
            // The parameters are read as the server's operations read them,
            // and answered as they answer.
            if call.operation == "expand" {
                let input = ValueSetExpand::Input::try_from(parameters)?;
                let expanded = terminology
                    .expand(resolver, value_set(input.valueSet, input.url))
                    .await?;
                Ok(expanded.into_r4().expect("an R4 ValueSet"))
            } else {
                let input = ValueSetValidateCode::Input::try_from(parameters)?;
                let validation = terminology
                    .validate(resolver, value_set(input.valueSet, input.url), input.code)
                    .await?;
                Ok(r4::Resource::from(ValueSetValidateCode::Output {
                    result: FHIRBoolean {
                        value: Some(validation.result),
                        ..Default::default()
                    },
                    display: None,
                    message: Some(FHIRString {
                        value: Some(validation.message),
                        ..Default::default()
                    }),
                }))
            }
        })
    });
    if let Some(reason) = unreadable
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        return Answer::Unreadable(reason);
    }
    let (status, resource) = match result {
        Ok(resource) => (200, resource),
        Err(error) => (
            error.http_status(),
            r4::Resource::OperationOutcome(r4::OperationOutcome {
                issue: error.outcome().issue.clone(),
                ..Default::default()
            }),
        ),
    };
    let body = serde_json::to_value(&resource).expect("a resource serializes");
    Answer::Response { status, body }
}
