use base64::{Engine as _, engine::general_purpose};
use futures::future::{BoxFuture, try_join};
use haste_fhir_client::{FHIRClient, url::ParsedParameters};
use haste_fhir_generated_ops::shared::ViewDefinitionRun;
use haste_fhir_model::{
    AnyResourceType, BundleEntry, FHIRRelease, Resource, terminology::IssueType,
};
use haste_fhir_model::{
    datetime::Instant,
    shared::generated::resources::{Binary, ViewDefinitionSelect},
    terminology::{BoundCode, HttpVerb, OutputFormatCodes},
    types::{FHIRBase64Binary, FHIRBoolean, FHIRCode, FHIRInstant, FHIRString, Reference},
    views::ViewDefinitionView,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::{Config, Context, FPEngine};
use haste_reflect::MetaValue;
use itertools::Itertools as _;
use ordermap::OrderMap;
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use crate::conversions::primitives::PrimitiveValue;

mod compartment;
mod conversions;
mod output;
#[cfg(test)]
mod tests;
mod union;

/// An undefined constant or an unparsable expression is the caller's mistake, and an expression
/// too costly to evaluate answers 422 like a run past its limits; any other `FHIRPath` failure
/// stays a server error.
fn fhirpath_error(e: &haste_fhirpath::FHIRPathError, message: String) -> OperationOutcomeError {
    match e {
        haste_fhirpath::FHIRPathError::UndefinedConstant(_)
        | haste_fhirpath::FHIRPathError::ParseError(_) => invalid(message),
        haste_fhirpath::FHIRPathError::TooCostly(_) => {
            let error = OperationOutcomeError::error(IssueType::too_costly(), message);
            OperationOutcomeError::unprocessable(error.outcome().clone())
        }
        _ => OperationOutcomeError::error(IssueType::exception(), message),
    }
}

fn reference_value(reference: &Reference) -> Result<String, OperationOutcomeError> {
    reference
        .reference
        .as_ref()
        .and_then(|r| r.value.clone())
        .ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                "Reference.reference is required".to_string(),
            )
        })
}

fn invalid(message: String) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message)
}

/// The id a `<resource_type>/<id>` reference names, if it names one of that type.
fn reference_id<'a>(reference: &'a str, resource_type: &str) -> Option<&'a str> {
    reference
        .strip_prefix(resource_type)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|rest| rest.split('/').next())
        .filter(|id| !id.is_empty())
}

/// Reads the current version of each `(type, id)`, leaving out the keys that don't resolve. The
/// server backs it with reads made as the caller, so a run's `patient` and `group`s are ones the
/// caller may read.
pub type ReadMany<CTX> = Arc<
    dyn Fn(
            CTX,
            Vec<(AnyResourceType, String)>,
        ) -> BoxFuture<'static, Result<Vec<Resource>, OperationOutcomeError>>
        + Send
        + Sync,
>;

/// Keys one batch read takes.
const SCOPE_KEYS_PER_READ: usize = 1000;

/// The id the scope `parameter` names, refused when it isn't a reference to `resource_type`.
fn scope_id(
    parameter: &str,
    reference: &Reference,
    resource_type: AnyResourceType,
) -> Result<String, OperationOutcomeError> {
    let value = reference_value(reference)?;
    reference_id(&value, resource_type.as_ref())
        .map(str::to_string)
        .ok_or_else(|| {
            invalid(format!(
                "'{parameter}' must reference a {}, not '{value}'.",
                resource_type.as_ref()
            ))
        })
}

/// The patients a run is limited to: `None` without `patient` or `group` (or with resources sent
/// inline), else the ids of the Patients every given parameter allows. Both are limits, so with
/// both a run covers only the `patient` and only if it is in a group. An empty list means no
/// resource qualifies.
///
/// The Patient and the Groups are read in one batch; one the server doesn't have is refused.
/// Members that aren't Patients are left out: only the Patient compartment is supported.
async fn patient_scope<CTX: Clone>(
    context: CTX,
    read_many: &ReadMany<CTX>,
    input: &ViewDefinitionRun::Input,
) -> Result<Option<Vec<String>>, OperationOutcomeError> {
    if input.resource.is_some() {
        return Ok(None);
    }

    let patient = input
        .patient
        .as_ref()
        .map(|reference| scope_id("patient", reference, AnyResourceType::Patient))
        .transpose()?;
    let groups = input
        .group
        .iter()
        .flatten()
        .map(|reference| scope_id("group", reference, AnyResourceType::Group))
        .collect::<Result<Vec<_>, _>>()?;
    if patient.is_none() && groups.is_empty() {
        return Ok(None);
    }

    let keys = patient
        .iter()
        .map(|id| (AnyResourceType::Patient, id.clone()))
        .chain(groups.iter().map(|id| (AnyResourceType::Group, id.clone())))
        .collect::<Vec<_>>();
    let mut found = HashMap::new();
    for chunk in keys.chunks(SCOPE_KEYS_PER_READ) {
        for resource in read_many(context.clone(), chunk.to_vec()).await? {
            if let Some(id) = resource.id().clone() {
                found.insert((resource.resource_type(), id), resource);
            }
        }
    }

    if let Some(id) = &patient
        && !found.contains_key(&(AnyResourceType::Patient, id.clone()))
    {
        return Err(invalid(format!("Patient with id '{id}' not found.")));
    }

    let mut members = Vec::new();
    for id in &groups {
        let Some(group) = found
            .get(&(AnyResourceType::Group, id.clone()))
            .and_then(Resource::as_group)
        else {
            return Err(invalid(format!("Group with id '{id}' not found.")));
        };
        members.extend(group.member_entities().into_iter().filter_map(|entity| {
            let entity = entity.reference.as_ref()?.value.as_ref()?;
            reference_id(entity, AnyResourceType::Patient.as_ref()).map(str::to_string)
        }));
    }
    members.sort_unstable();
    members.dedup();

    Ok(Some(match patient {
        Some(patient) if groups.is_empty() => vec![patient],
        Some(patient) => members
            .into_iter()
            .filter(|member| *member == patient)
            .collect(),
        None => members,
    }))
}

async fn resolve_view_definition<
    'a,
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: CTX,
    client: &Client,
    input: &'a ViewDefinitionRun::Input,
) -> Result<Cow<'a, Resource>, OperationOutcomeError> {
    if input.viewResource.is_some() && input.viewReference.is_some() {
        return Err(invalid(
            "Only one of viewResource and viewReference may be provided.".to_string(),
        ));
    }

    if let Some(view_resource) = &input.viewResource {
        // The operation's input reads it as a ViewDefinition.
        Ok(Cow::Borrowed(view_resource))
    } else if let Some(view_definition_reference) = input.viewReference.as_ref() {
        let view_definition_reference = view_definition_reference
            .reference
            .as_ref()
            .ok_or_else(|| {
                OperationOutcomeError::error(
                    IssueType::invalid(),
                    "viewReference.reference is required".to_string(),
                )
            })?
            .value
            .as_ref()
            .ok_or_else(|| {
                OperationOutcomeError::error(
                    IssueType::invalid(),
                    "viewReference.reference.value is required".to_string(),
                )
            })?;

        let reference_pieces = view_definition_reference.split('/').collect::<Vec<_>>();

        let view_definition_id = reference_pieces
            .last()
            .ok_or_else(|| {
                OperationOutcomeError::error(
                    IssueType::invalid(),
                    "Invalid viewReference.reference format".to_string(),
                )
            })?
            .to_string();

        let result = client
            .read(
                context,
                AnyResourceType::ViewDefinition,
                view_definition_id.clone(),
            )
            .await?
            .ok_or_else(|| {
                OperationOutcomeError::error(
                    IssueType::not_found(),
                    format!("ViewDefinition not found with id '{view_definition_id:?}'"),
                )
            })?;

        if result.as_view_definition().is_some() {
            Ok(Cow::Owned(result))
        } else {
            Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "Referenced resource is not a ViewDefinition".to_string(),
            ))
        }
    } else {
        Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Either viewResource or viewReference must be provided".to_string(),
        ))
    }
}

/// Bounds on one run. The operation answers synchronously with one table, so a run that would
/// pass any of them is refused rather than answered with part of the table.
#[derive(Debug, Clone, Copy)]
pub struct RunLimits {
    /// Most rows a run returns. A larger `_limit` is refused.
    pub max_rows: usize,
    /// Most resources a run reads from storage, earlier versions included.
    pub max_resources: usize,
    /// Most steps a run takes to build its rows. A step is an expression evaluated, a select
    /// read on a node, or a column value written. The rows don't bound the steps: a nested
    /// select is read on every node of the selects around it, and gives no row where one of
    /// its own selects gives none.
    pub max_steps: usize,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            max_rows: 10_000,
            max_resources: 50_000,
            max_steps: 10_000_000,
        }
    }
}

/// Steps a run takes between two pauses. Its steps wait on nothing, so without the pauses a
/// long run would keep its thread from the server's other requests.
const STEPS_PER_PAUSE: usize = 1000;

/// The steps a run has taken, counted against [`RunLimits::max_steps`].
struct Steps {
    taken: AtomicUsize,
    /// What `taken` was at the last pause.
    paused_at: AtomicUsize,
    max: usize,
}

impl Steps {
    fn new(max: usize) -> Self {
        Self {
            taken: AtomicUsize::new(0),
            paused_at: AtomicUsize::new(0),
            max,
        }
    }

    /// Counts `steps` more, refusing the run past `max_steps`.
    fn take(&self, steps: usize) -> Result<(), OperationOutcomeError> {
        let taken = self
            .taken
            .fetch_add(steps, Ordering::Relaxed)
            .saturating_add(steps);
        if taken > self.max {
            return Err(too_costly(&format!(
                "The view takes more than {} steps, the most one run takes.",
                self.max
            )));
        }
        Ok(())
    }

    /// Counts one more step, and lets the runtime's other tasks run once in every
    /// [`STEPS_PER_PAUSE`].
    async fn step(&self) -> Result<(), OperationOutcomeError> {
        self.take(1)?;

        let taken = self.taken.load(Ordering::Relaxed);
        if taken.saturating_sub(self.paused_at.load(Ordering::Relaxed)) >= STEPS_PER_PAUSE {
            self.paused_at.store(taken, Ordering::Relaxed);
            tokio::task::yield_now().await;
        }
        Ok(())
    }
}

/// Resources fetched per round trip.
const PAGE_SIZE: usize = 1000;

/// Patients one compartment search covers. Larger lists are searched in batches.
const PATIENTS_PER_SEARCH: usize = 100;

/// Deepest one search pages. Elasticsearch refuses `_offset` + `_count` past 10,000 by default
/// (`index.max_result_window`), and deep offsets get slow on Postgres.
const MAX_SEARCH_DEPTH: usize = 10_000;

/// Refuses a run that would pass a limit: 422, as the request is well formed but past this
/// server's limits (the same answer as an `ImplementationGuide/$install` that is too large).
fn too_costly(what: &str) -> OperationOutcomeError {
    let error = OperationOutcomeError::error(
        IssueType::too_costly(),
        format!("{what} Narrow the run with _limit, patient, group or _since."),
    );
    OperationOutcomeError::unprocessable(error.outcome().clone())
}

/// Refuses parameters this server doesn't take, before anything is read.
fn check_parameters(
    input: &ViewDefinitionRun::Input,
    limits: &RunLimits,
) -> Result<(), OperationOutcomeError> {
    if input.source.is_some() {
        return Err(invalid(
            "The server does not support the source parameter.".to_string(),
        ));
    }

    match requested_limit(input) {
        Some(limit) if limit > limits.max_rows => Err(invalid(format!(
            "_limit {limit} is above {}, the most rows one run returns.",
            limits.max_rows
        ))),
        _ => Ok(()),
    }
}

/// What every page of a run is processed with.
struct Run<'v> {
    fp_engine: &'v FPEngine,
    variables: Arc<HashMap<String, &'v dyn MetaValue>>,
    view_definition: &'v dyn ViewDefinitionView,
    where_clauses: Vec<&'v str>,
    /// The project's release, which the view's type is of.
    release: FHIRRelease,
    resource_type: AnyResourceType,
    /// The caller's `_limit`.
    limit: Option<usize>,
    limits: RunLimits,
    steps: Steps,
}

/// Adds the rows of `resources`: those of the view's type that pass its `where`. Returns whether
/// the run has all the rows it asked for. Without `_limit`, more than `max_rows` refuses the run.
///
/// A resource's rows are built only as far as the run can use them: up to `_limit`, else one row
/// past `max_rows`, which is all it takes to refuse the run. At least one is built, so that a
/// `_limit` of 0 still reports a mistake in the view.
async fn add_rows<'v, 'r>(
    run: &Run<'v>,
    resources: impl IntoIterator<Item = &'r dyn MetaValue>,
    rows: &mut Vec<Row<'v>>,
) -> Result<bool, OperationOutcomeError> {
    let cap = run
        .limit
        .unwrap_or_else(|| run.limits.max_rows.saturating_add(1));

    for resource in resources_of_type(resources, run.resource_type) {
        if !passes_where_clauses(
            run.fp_engine,
            run.variables.clone(),
            &run.where_clauses,
            resource,
            &run.steps,
        )
        .await?
        {
            continue;
        }

        rows.extend(
            process_resource(
                run.fp_engine,
                run.variables.clone(),
                run.view_definition,
                resource,
                cap.saturating_sub(rows.len()).max(1),
                &run.steps,
            )
            .await?,
        );

        match run.limit {
            Some(limit) if rows.len() >= limit => {
                rows.truncate(limit);
                return Ok(true);
            }
            None if rows.len() > run.limits.max_rows => {
                return Err(too_costly(&format!(
                    "The view gives more than {} rows, the most one run returns.",
                    run.limits.max_rows
                )));
            }
            _ => {}
        }
    }

    Ok(false)
}

/// Counts `count` more resources read, refusing the run past `max_resources`.
fn count_read(
    read: &mut usize,
    count: usize,
    limits: &RunLimits,
) -> Result<(), OperationOutcomeError> {
    *read += count;
    if *read > limits.max_resources {
        return Err(too_costly(&format!(
            "The run reads more than {} resources, the most one run reads.",
            limits.max_resources
        )));
    }
    Ok(())
}

/// The view's rows: over the resources sent with the request, else over the server's data,
/// limited to the patients of `scope` (see [`patient_scope`]) and to `_since`.
async fn view_rows<
    'v,
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: CTX,
    client: &Client,
    run: &Run<'v>,
    input: &ViewDefinitionRun::Input,
    scope: Option<Vec<String>>,
) -> Result<Vec<Row<'v>>, OperationOutcomeError> {
    let mut rows = Vec::new();

    if let Some(resources) = &input.resource {
        add_rows(
            run,
            resources.iter().map(|resource| resource as &dyn MetaValue),
            &mut rows,
        )
        .await?;
        return Ok(rows);
    }

    let since = input.since.as_ref().and_then(|since| since.value.as_ref());

    match scope {
        None => rows_from_history(context, client, run, since, &mut rows).await?,
        Some(patients) => {
            rows_from_compartments(context, client, run, &patients, since, &mut rows).await?;
        }
    }

    Ok(rows)
}

/// Rows from the current resources of the view's type, newest first. The type's history is read
/// a page at a time; the first entry of an id is its current version, so later ones are skipped.
async fn rows_from_history<
    'v,
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: CTX,
    client: &Client,
    run: &Run<'v>,
    since: Option<&Instant>,
    rows: &mut Vec<Row<'v>>,
) -> Result<(), OperationOutcomeError> {
    let mut seen = HashSet::new();
    let mut read = 0;
    let mut offset = 0;

    loop {
        let mut parameters = vec![
            ("_count".to_string(), vec![PAGE_SIZE.to_string()]),
            ("_offset".to_string(), vec![offset.to_string()]),
        ];
        if let Some(since) = since {
            parameters.push(("_since".to_string(), vec![since.to_string()]));
        }

        let entries = client
            .history_type(context.clone(), run.resource_type, parameters.into())
            .await?
            .entry
            .unwrap_or_default();
        let last_page = entries.len() < PAGE_SIZE;

        count_read(&mut read, entries.len(), &run.limits)?;
        let current = current_versions(entries, &mut seen, since);
        if add_rows(run, current.iter().map(|r| r as &dyn MetaValue), rows).await? || last_page {
            return Ok(());
        }

        offset += PAGE_SIZE;
    }
}

/// Rows from the compartments of `patients`, in id order. Each compartment parameter is searched
/// a batch of patients and a page at a time. A resource in several compartments counts once.
async fn rows_from_compartments<
    'v,
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: CTX,
    client: &Client,
    run: &Run<'v>,
    patients: &[String],
    since: Option<&Instant>,
    rows: &mut Vec<Row<'v>>,
) -> Result<(), OperationOutcomeError> {
    let mut seen = HashSet::new();
    let mut read = 0;

    for parameter in compartment::patient_search_parameters(run.release, run.resource_type)? {
        for patients in patients.chunks(PATIENTS_PER_SEARCH) {
            let mut offset = 0;

            loop {
                if offset >= MAX_SEARCH_DEPTH {
                    return Err(too_costly(&format!(
                        "More than {MAX_SEARCH_DEPTH} {} resources match one search of these \
                         patients.",
                        run.resource_type.as_ref()
                    )));
                }

                let resources: Vec<Resource> = client
                    .search_type(
                        context.clone(),
                        run.resource_type,
                        compartment_search(&parameter, patients, since, offset),
                    )
                    .await?
                    .entry
                    .into_iter()
                    .flatten()
                    .filter_map(|entry| entry.resource.map(|resource| *resource))
                    .collect();
                let last_page = resources.len() < PAGE_SIZE;

                count_read(&mut read, resources.len(), &run.limits)?;
                let unseen: Vec<Resource> = resources
                    .into_iter()
                    .filter(|resource| seen.insert(resource.id().clone()))
                    .collect();
                if add_rows(run, unseen.iter().map(|r| r as &dyn MetaValue), rows).await? {
                    return Ok(());
                }
                if last_page {
                    break;
                }

                offset += PAGE_SIZE;
            }
        }
    }

    Ok(())
}

/// One page of the resources whose compartment `parameter` names one of `patients`, sorted by id
/// so pages don't overlap, and changed after `since` when given.
fn compartment_search(
    parameter: &str,
    patients: &[String],
    since: Option<&Instant>,
    offset: usize,
) -> ParsedParameters {
    let values = patients
        .iter()
        .map(|id| {
            if parameter == "_id" {
                id.clone()
            } else {
                format!("{}/{id}", AnyResourceType::Patient.as_ref())
            }
        })
        .collect();

    let mut parameters = vec![
        (parameter.to_string(), values),
        ("_sort".to_string(), vec!["_id".to_string()]),
        ("_count".to_string(), vec![PAGE_SIZE.to_string()]),
        ("_offset".to_string(), vec![offset.to_string()]),
    ];
    if let Some(since) = since {
        parameters.push((
            "_lastUpdated".to_string(),
            vec![format!("gt{}", since.to_string())],
        ));
    }

    parameters.into()
}

/// The client-requested `_limit`, if any: the most output rows to return.
fn requested_limit(input: &ViewDefinitionRun::Input) -> Option<usize> {
    input
        .limit
        .as_ref()
        .and_then(|limit| limit.value)
        .and_then(|limit| usize::try_from(limit).ok())
}

/// The resource type a view runs over (`ViewDefinition.resource`), one of `release`.
fn view_resource_type(
    release: FHIRRelease,
    view_definition: &dyn ViewDefinitionView,
) -> Result<AnyResourceType, OperationOutcomeError> {
    let Some(resource_type) = view_definition.resource() else {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "ViewDefinition.resource is required".to_string(),
        ));
    };

    AnyResourceType::parse(release, resource_type).map_err(|e| {
        OperationOutcomeError::error(IssueType::invalid(), format!("Invalid resource type: {e}"))
    })
}

/// The current version of each resource in a page of history, newest first as the history is.
/// `seen` carries the ids of earlier pages: a view has one row set per resource, so earlier
/// versions are dropped. A resource whose latest entry is a delete is left out, as is one not
/// changed after `since` (history's `_since` also returns versions made at that instant).
fn current_versions(
    entries: Vec<BundleEntry>,
    seen: &mut HashSet<Option<String>>,
    since: Option<&Instant>,
) -> Vec<Resource> {
    entries
        .into_iter()
        .filter_map(|entry| {
            let resource = *entry.resource?;
            if !seen.insert(resource.id().clone()) {
                return None;
            }

            let deleted = entry
                .request
                .is_some_and(|request| request.method == HttpVerb::delete());

            (!deleted && changed_after(&resource, since)).then_some(resource)
        })
        .collect()
}

/// Whether `resource` changed after `since`. Always without `since`, and for a resource with no
/// `meta.lastUpdated`, as the specification allows.
fn changed_after(resource: &dyn MetaValue, since: Option<&Instant>) -> bool {
    let Some(Instant::Iso8601(since)) = since else {
        return true;
    };

    resource
        .get_field("meta")
        .and_then(|meta| meta.get_field("lastUpdated"))
        .and_then(|updated| updated.as_any().downcast_ref::<FHIRInstant>())
        .and_then(|updated| updated.value.as_ref())
        .is_none_or(|Instant::Iso8601(updated)| updated > since)
}

fn build_hashmap_fp_variables(
    viewdefinition: &dyn ViewDefinitionView,
) -> HashMap<String, &dyn MetaValue> {
    let mut hashmap = HashMap::new();

    for constant in viewdefinition.constant() {
        // Pass the inner primitive: the choice enum's `as_any` is its Box, which number and boolean downcasts reject.
        if let (Some(name), Some(value)) = (
            constant.name.value.as_ref(),
            constant.value.flatten().first().copied(),
        ) {
            hashmap.insert(name.clone(), value);
        }
    }

    hashmap
}

/// Column values by name. Names borrow from the view.
type Row<'a> = OrderMap<&'a str, OutputResults>;

/// The first `cap` rows of the cross product of two row sets, `left`'s columns first. Each
/// value of the rows it writes is a step.
fn join<'a>(
    left: &[Row<'a>],
    mut right: Vec<Row<'a>>,
    cap: usize,
    steps: &Steps,
) -> Result<Vec<Row<'a>>, OperationOutcomeError> {
    let copy = |(&name, value): (&&'a str, &OutputResults)| (name, value.clone());

    // Each row of `left` takes all of `right` in turn, so no row of `right` past `cap` is used.
    right.truncate(cap);

    // The fold's empty start row: `right` is the product as it is.
    if let [row] = left
        && row.is_empty()
    {
        return Ok(right);
    }

    // The rows of a set have the same columns.
    let rows = left.len().saturating_mul(right.len()).min(cap);
    let columns = left.first().map_or(0, Row::len) + right.first().map_or(0, Row::len);
    steps.take(rows.saturating_mul(columns))?;

    Ok(match left {
        // Usual case: move the right rows instead of copying them.
        [row] => right
            .into_iter()
            .map(|r| row.iter().map(copy).chain(r).collect())
            .collect(),
        _ => left
            .iter()
            .cartesian_product(&right)
            .take(cap)
            .map(|(l, r)| l.iter().chain(r).map(copy).collect())
            .collect(),
    })
}

// Need to distinguish between a scalar value and a collection of values for each column in the output. This enum helps to represent that distinction.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
enum OutputResults {
    Scalar(Option<PrimitiveValue>),
    Collection(Vec<Option<PrimitiveValue>>),
}

/// A resource's rows: the cross product of each select's rows, built as far as its first `cap`
/// rows. Rows borrow only from the view (`'v`), not from the resource (`'r`), so a page of
/// resources can go once its rows are made.
async fn process_resource<'r, 'v: 'r>(
    fp_engine: &'r FPEngine,
    variables: Arc<HashMap<String, &'r dyn MetaValue>>,
    view_definition: &'v dyn ViewDefinitionView,
    input: &'r dyn MetaValue,
    cap: usize,
    steps: &'r Steps,
) -> Result<Vec<Row<'v>>, OperationOutcomeError> {
    let fp_config = Arc::new(
        Config::builder()
            .with_variable_resolver(haste_fhirpath::ExternalConstantResolver::Variable(
                variables,
            ))
            .with_resource_id(resource_id(input).unwrap_or_default().to_string()),
    );

    let per_select = select_rows(
        fp_engine,
        &fp_config,
        view_definition.select(),
        input,
        1,
        cap,
        steps,
    )
    .await?;

    per_select
        .into_iter()
        .try_fold(vec![Row::new()], |rows, more| join(&rows, more, cap, steps))
}

/// Evaluates `path` on `node`, a step; `what` names the expression in errors.
async fn evaluate<'a>(
    fp_engine: &FPEngine,
    fp_config: &Arc<Config<'a>>,
    path: &str,
    node: &'a dyn MetaValue,
    what: &str,
    steps: &Steps,
) -> Result<Context<'a>, OperationOutcomeError> {
    steps.step().await?;

    fp_engine
        .evaluate_with_config(path, vec![node], fp_config.clone())
        .await
        .map_err(|e| fhirpath_error(&e, format!("Error evaluating {what}: {e}")))
}

/// Nodes and the evaluations that found them. Computed nodes live in an evaluation's arena, so
/// keep the evaluations while the nodes are in use.
type Nodes<'a> = (Vec<&'a dyn MetaValue>, Vec<Context<'a>>);

fn nodes_of(found: Context<'_>) -> Nodes<'_> {
    (found.values().to_vec(), vec![found])
}

/// Same limit as `FHIRPath` `repeat()`.
const REPEAT_ITEM_LIMIT: usize = 10_000;

/// Items a `repeat` reaches from `input`, depth first in document order. Each item is taken once,
/// so every walk ends.
async fn walk_repeat<'a>(
    fp_engine: &FPEngine,
    fp_config: &Arc<Config<'a>>,
    paths: &[FHIRString],
    input: &'a dyn MetaValue,
    steps: &Steps,
) -> Result<Nodes<'a>, OperationOutcomeError> {
    let (mut nodes, mut arenas) = (Vec::new(), Vec::new());
    let mut seen = HashSet::new();
    // The input is walked but is not an item.
    let mut stack = vec![(input, false)];

    while let Some((node, is_item)) = stack.pop() {
        if is_item {
            // Keyed by type too: a struct and its first field share an address.
            if !seen.insert((
                std::ptr::from_ref(node).cast::<()>().addr(),
                node.fhir_type(),
            )) {
                continue;
            }
            if nodes.len() >= REPEAT_ITEM_LIMIT {
                return Err(OperationOutcomeError::error(
                    IssueType::exception(),
                    format!("repeat produced more than {REPEAT_ITEM_LIMIT} items"),
                ));
            }
            nodes.push(node);
        }

        // Reversed so the first child pops first.
        let start = stack.len();
        for path in paths.iter().filter_map(|path| path.value.as_deref()) {
            let found =
                evaluate(fp_engine, fp_config, path, node, "repeat expression", steps).await?;
            if !found.is_empty() {
                stack.extend(found.values().iter().map(|&child| (child, true)));
                arenas.push(found);
            }
        }
        stack[start..].reverse();
    }

    Ok((nodes, arenas))
}

/// Each select's rows on `node`, in order: as many as the first `cap` rows of their cross product
/// use. `later` counts the rows joined after the selects: a `unionAll`'s, or 1 without one.
///
/// The product repeats the later rows under each earlier one, so the selects are read from the
/// last one back: the rows read so far say how few the select before them can add, and each
/// select is asked for no more. The rows built stay near `cap`, however many the selects
/// multiply to.
async fn select_rows<'r, 'v: 'r>(
    fp_engine: &'r FPEngine,
    fp_config: &Arc<Config<'r>>,
    selects: &'v [ViewDefinitionSelect],
    node: &'r dyn MetaValue,
    mut later: usize,
    cap: usize,
    steps: &'r Steps,
) -> Result<Vec<Vec<Row<'v>>>, OperationOutcomeError> {
    let mut per_select = Vec::with_capacity(selects.len());

    for select in selects.iter().rev() {
        // With no later rows the product stays empty. The select is still read, so that a
        // mistake in it is reported.
        let wanted = if later == 0 { 1 } else { cap.div_ceil(later) };
        let rows =
            process_select(fp_engine, fp_config.clone(), select, node, wanted, steps).await?;

        later = later.saturating_mul(rows.len()).min(cap);
        per_select.push(rows);
    }

    per_select.reverse();
    Ok(per_select)
}

/// The first `cap` rows of a `unionAll` on `node`: each branch's rows, one branch after another.
async fn union_rows<'r, 'v: 'r>(
    fp_engine: &'r FPEngine,
    fp_config: &Arc<Config<'r>>,
    branches: &'v [ViewDefinitionSelect],
    node: &'r dyn MetaValue,
    cap: usize,
    steps: &'r Steps,
) -> Result<Vec<Row<'v>>, OperationOutcomeError> {
    let mut rows = Vec::new();

    for branch in branches {
        let room = cap.saturating_sub(rows.len());
        if room == 0 {
            break;
        }

        rows.extend(process_select(fp_engine, fp_config.clone(), branch, node, room, steps).await?);
    }

    Ok(rows)
}

/// A select's first `cap` rows: per focus node, its columns joined with its nested and `unionAll`
/// rows. The focus nodes are the `forEach`, `forEachOrNull` or `repeat` items, else the input.
///
/// Reading the select is a step, and so is each focus node it is read on.
fn process_select<'r, 'v: 'r>(
    fp_engine: &'r FPEngine,
    fp_config: Arc<Config<'r>>,
    select: &'v ViewDefinitionSelect,
    input: &'r dyn MetaValue,
    cap: usize,
    steps: &'r Steps,
) -> BoxFuture<'r, Result<Vec<Row<'v>>, OperationOutcomeError>> {
    Box::pin(async move {
        steps.step().await?;

        let for_each = select.forEach.as_ref().and_then(|p| p.value.as_deref());
        let for_each_or_null = select
            .forEachOrNull
            .as_ref()
            .and_then(|p| p.value.as_deref());

        // `_arenas` keeps `nodes` valid until the rows are built.
        let (nodes, _arenas) = match (for_each, for_each_or_null, select.repeat.as_deref()) {
            (Some(path), _, _) => nodes_of(
                evaluate(
                    fp_engine,
                    &fp_config,
                    path,
                    input,
                    "forEach expression",
                    steps,
                )
                .await?,
            ),
            (None, Some(path), _) => nodes_of(
                evaluate(
                    fp_engine,
                    &fp_config,
                    path,
                    input,
                    "forEachOrNull expression",
                    steps,
                )
                .await?,
            ),
            (None, None, Some(paths)) => {
                walk_repeat(fp_engine, &fp_config, paths, input, steps).await?
            }
            (None, None, None) => (vec![input], Vec::new()),
        };

        if nodes.is_empty() && for_each.is_none() && for_each_or_null.is_some() {
            let mut null_row = Row::new();
            collect_null_columns(select, &mut null_row, steps)?;
            return Ok(vec![null_row]);
        }

        let mut rows = Vec::with_capacity(nodes.len().min(cap));
        for node in nodes {
            let room = cap.saturating_sub(rows.len());
            if room == 0 {
                break;
            }
            steps.step().await?;

            let columns = column_row(fp_engine, &fp_config, select, node, steps).await?;
            let union = match select.unionAll.as_deref() {
                Some(branches) => {
                    Some(union_rows(fp_engine, &fp_config, branches, node, room, steps).await?)
                }
                None => None,
            };
            let nested = select_rows(
                fp_engine,
                &fp_config,
                select.select.as_deref().unwrap_or_default(),
                node,
                union.as_ref().map_or(1, Vec::len),
                room,
                steps,
            )
            .await?;

            rows.extend(
                nested
                    .into_iter()
                    .chain(union)
                    .try_fold(vec![columns], |rows, more| join(&rows, more, room, steps))?,
            );
        }

        Ok(rows)
    })
}

/// Adds a null for every column of the select, its nested selects and its `unionAll` branches.
/// Each of these selects is a step, and so is each null.
fn collect_null_columns<'a>(
    select_statement: &'a ViewDefinitionSelect,
    row: &mut Row<'a>,
    steps: &Steps,
) -> Result<(), OperationOutcomeError> {
    steps.take(1 + select_statement.column.as_ref().map_or(0, Vec::len))?;

    for column in select_statement.column.iter().flatten() {
        let Some(name) = column.name.value.as_deref() else {
            return Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "Column name is required".to_string(),
            ));
        };

        row.insert(name, OutputResults::Scalar(None));
    }

    for nested in select_statement
        .select
        .iter()
        .flatten()
        .chain(select_statement.unionAll.iter().flatten())
    {
        collect_null_columns(nested, row, steps)?;
    }

    Ok(())
}

/// A select's own columns on `node`, as one row.
async fn column_row<'r, 'v>(
    fp_engine: &FPEngine,
    fp_config: &Arc<Config<'r>>,
    select: &'v ViewDefinitionSelect,
    node: &'r dyn MetaValue,
    steps: &Steps,
) -> Result<Row<'v>, OperationOutcomeError> {
    let mut row = Row::new();

    for column in select.column.iter().flatten() {
        let Some(path) = column.path.value.as_deref() else {
            return Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "Column path is required".to_string(),
            ));
        };

        let Some(name) = column.name.value.as_deref() else {
            return Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "Column name is required".to_string(),
            ));
        };

        let found = evaluate(fp_engine, fp_config, path, node, "expression", steps).await?;
        let values = found.values();

        let column_type = column
            .type_
            .as_ref()
            .and_then(|t| t.value.as_deref())
            .unwrap_or_else(|| values.first().map_or("string", |value| value.fhir_type()));
        let convert = |value: &&dyn MetaValue| {
            conversions::primitives::convert_meta_value(column_type, *value)
        };

        let value = if column.collection.as_ref().and_then(|c| c.value) == Some(true) {
            OutputResults::Collection(values.iter().map(convert).collect::<Result<_, _>>()?)
        } else {
            match values {
                [] => OutputResults::Scalar(None),
                [value] => OutputResults::Scalar(convert(value)?),
                _ => {
                    return Err(OperationOutcomeError::error(
                        IssueType::invalid(),
                        "Column result is a collection but the column is not marked as a collection"
                            .to_string(),
                    ));
                }
            }
        };

        row.insert(name, value);
    }

    Ok(row)
}

/// The resources a view runs over: those of its resource type. A Bundle of another type stands
/// for its entries, so its entries of that type are kept. Resources sent with the request can be
/// of any type, and a view gives rows only for its own. A resource of any release is read by
/// reflection, as the view reads it.
fn resources_of_type<'r>(
    resources: impl IntoIterator<Item = &'r dyn MetaValue>,
    resource_type: AnyResourceType,
) -> Vec<&'r dyn MetaValue> {
    let mut matching = Vec::new();
    for resource in resources {
        if resource.fhir_type() == resource_type.as_ref() {
            matching.push(resource);
        } else if resource.fhir_type() == AnyResourceType::Bundle.as_ref() {
            matching.extend(
                bundle_resources(resource)
                    .into_iter()
                    .filter(|resource| resource.fhir_type() == resource_type.as_ref()),
            );
        }
    }

    matching
}

/// The resources of the entries of `bundle`, a Bundle of any release.
fn bundle_resources(bundle: &dyn MetaValue) -> Vec<&dyn MetaValue> {
    let mut entries = Vec::new();
    if let Some(entry) = bundle.get_field("entry") {
        entry.flatten_into(&mut entries);
    }

    let mut resources = Vec::new();
    for entry in entries {
        if let Some(resource) = entry.get_field("resource") {
            resource.flatten_into(&mut resources);
        }
    }
    resources
}

/// The id of `resource`, of any release.
fn resource_id(resource: &dyn MetaValue) -> Option<&str> {
    resource
        .get_field("id")?
        .as_any()
        .downcast_ref::<String>()
        .map(String::as_str)
}

async fn passes_where_clauses(
    fp_engine: &FPEngine,
    variables: Arc<HashMap<String, &dyn MetaValue>>,
    where_clauses: &[&str],
    resource: &dyn MetaValue,
    steps: &Steps,
) -> Result<bool, OperationOutcomeError> {
    for where_clause in where_clauses {
        steps.step().await?;

        let result = fp_engine
            .evaluate_with_config(
                where_clause,
                vec![resource],
                Arc::new(Config::builder().with_variable_resolver(
                    haste_fhirpath::ExternalConstantResolver::Variable(variables.clone()),
                )),
            )
            .await
            .map_err(|e| {
                fhirpath_error(&e, format!("Error evaluating where clause expression: {e}"))
            })?;

        // An empty result excludes the resource, like `false`.
        if result.is_empty() {
            return Ok(false);
        }

        let bool_results = result
            .iter()
            .map(|v| match v.fhir_type() {
                "boolean" => Ok(v
                    .as_any()
                    .downcast_ref::<FHIRBoolean>()
                    .and_then(|b| b.value.as_ref())
                    .unwrap_or(&false)),
                "http://hl7.org/fhirpath/System.Boolean" => {
                    Ok(v.as_any().downcast_ref::<bool>().unwrap_or(&false))
                }
                _ => Err(OperationOutcomeError::error(
                    IssueType::invalid(),
                    format!(
                        "Where clause expression must evaluate to a boolean, got: {}",
                        v.fhir_type()
                    ),
                )),
            })
            .collect::<Result<Vec<_>, _>>()?;

        if bool_results.iter().any(|v| !**v) {
            return Ok(false);
        }
    }

    Ok(true)
}

async fn process_view_definition<
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: CTX,
    client: Arc<Client>,
    release: FHIRRelease,
    view_definition: &dyn ViewDefinitionView,
    input: &ViewDefinitionRun::Input,
    scope: Option<Vec<String>>,
    limits: RunLimits,
) -> Result<Binary, OperationOutcomeError> {
    union::check_unions(view_definition.select())?;

    let fp_engine = FPEngine::new();
    let run = Run {
        fp_engine: &fp_engine,
        variables: Arc::new(build_hashmap_fp_variables(view_definition)),
        view_definition,
        where_clauses: view_definition
            .where_()
            .iter()
            .filter_map(|w| w.path.value.as_deref())
            .collect(),
        release,
        resource_type: view_resource_type(release, view_definition)?,
        limit: requested_limit(input),
        limits,
        steps: Steps::new(limits.max_steps),
    };

    let results = view_rows(context, client.as_ref(), &run, input, scope).await?;

    let include_header = input
        .header
        .as_ref()
        .and_then(|header| header.value)
        .unwrap_or(true);

    let output_format = input
        .format
        .as_ref()
        .and_then(|v| v.value.as_ref())
        .and_then(|s| BoundCode::<OutputFormatCodes>::new(s))
        .unwrap_or(OutputFormatCodes::ndjson());

    // `contentType` is required on Binary; without it a client cannot read
    // the result back.
    let (content_type, data) = match &output_format {
        binding if binding == &OutputFormatCodes::csv() => {
            ("text/csv", output::csv::csv(&results, include_header)?)
        }
        binding if binding == &OutputFormatCodes::json() => {
            ("application/json", output::json::json(&results)?)
        }
        binding if binding == &OutputFormatCodes::ndjson() => {
            ("application/x-ndjson", output::ndjson::ndjson(results)?)
        }
        _ => {
            return Err(OperationOutcomeError::error(
                IssueType::not_supported(),
                format!("Output format '{output_format:?}' is not supported"),
            ));
        }
    };

    Ok(Binary {
        contentType: Box::new(FHIRCode {
            value: Some(content_type.to_string()),
            ..Default::default()
        }),
        data: Some(Box::new(FHIRBase64Binary {
            value: Some(general_purpose::STANDARD.encode(&data)),
            ..Default::default()
        })),
        ..Default::default()
    })
}

/// Runs a FHIR `ViewDefinition` and returns the generated result in the requested
/// output format.
///
/// The output format is read from the `_format` input parameter. If `_format` is
/// absent or does not contain a recognized [`OutputFormatCodes`] value, ndjson is
/// used, the specification's default.
///
/// A run that would pass `limits` is refused with `too-costly`.
///
/// The view is read through `client`; the `patient` and `group` resources that scope the run
/// through `read_many`, in one batch. `release` is the project's FHIR release: the view
/// runs over one of its resource types.
///
/// # Errors
///
/// Returns [`OperationOutcomeError`] if a parameter is refused, the view definition cannot be
/// resolved, the run would pass `limits`, or processing the view definition fails.
pub async fn view_definition_run<
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: CTX,
    client: Arc<Client>,
    release: FHIRRelease,
    read_many: &ReadMany<CTX>,
    input: &ViewDefinitionRun::Input,
    limits: RunLimits,
) -> Result<ViewDefinitionRun::Output, OperationOutcomeError> {
    check_parameters(input, &limits)?;

    // The view and the scope don't depend on each other, so they are looked up at once.
    let (view_definition, scope) = try_join(
        resolve_view_definition(context.clone(), client.as_ref(), input),
        patient_scope(context.clone(), read_many, input),
    )
    .await?;

    let view_definition = view_definition.as_view_definition().ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::invalid(),
            "The view is not a ViewDefinition".to_string(),
        )
    })?;
    let output = process_view_definition(
        context,
        client,
        release,
        view_definition,
        input,
        scope,
        limits,
    )
    .await?;

    Ok(ViewDefinitionRun::Output {
        return_: release.resource(output).ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::not_supported(),
                format!("A Binary of FHIR {} cannot be returned.", release.name()),
            )
        })?,
    })
}
