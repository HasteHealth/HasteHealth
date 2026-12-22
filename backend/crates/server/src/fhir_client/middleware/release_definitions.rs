//! The StructureDefinitions, ValueSets, CodeSystems and SearchParameters a
//! FHIR release ships (HL7's and Haste Health's own), served from memory
//! beside the project's. A read finds the project's first, then the
//! release's. A search lists the project's matches, then the release's, so a
//! project's copy of a canonical comes first; with `_sort` the two are merged
//! in order. Writes, vread and history are the project's: a release's
//! definitions have no versions.
//!
//! A search of these types supports less than one of other types: what the
//! in-memory search refuses (`:text`, a chain), and
//! `_include` and `_revinclude`, refuse the whole search rather than return
//! only the project's half, as do more values than the in-memory search takes
//! ([`MAX_VALUES`](haste_fhir_search::memory::search::MAX_VALUES)). A search
//! by a parameter the release doesn't define (a project's own, `_list`) finds
//! only the project's: the release's definitions aren't indexed by it.
use crate::{
    fhir_client::{
        ClientState, Lane, ServerCTX,
        middleware::{
            Backend, Middleware, Next, Output,
            storage::{search_options, to_bundle_entry},
        },
    },
    route_path::api_fhir_root_url,
};
use haste_fhir_client::{
    request::{
        FHIRReadResponse, FHIRRequest, FHIRResponse, FHIRSearchTypeRequest, FHIRSearchTypeResponse,
        HistoryRequest, SearchRequest, SearchResponse,
    },
    url::{Parameter, ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{
    Bundle, BundleEntry, FHIRRelease, PerRelease, Resource,
    shared::generated::resources::BundleEntrySearch,
    terminology::{IssueType, SearchEntryMode},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{
    DEFAULT_COUNT, MAX_COUNT,
    memory::search::{
        Matches, MemorySearch, Sort, SortValues, by_release_parameters, check_values,
    },
};
use std::sync::Arc;
use url::Url;

pub struct ReleaseDefinitions;

/// Each release's definitions, searched in memory. Built when a project of the
/// release first asks, and kept for the program, so the parameter values a
/// search works out are kept too.
static DEFINITIONS: PerRelease<MemorySearch> = PerRelease::new();

fn definitions(release: FHIRRelease) -> &'static MemorySearch {
    DEFINITIONS.get_or_init(release, || {
        MemorySearch::shipped(
            haste_artifacts::resources(release)
                .iter()
                .filter(|resource| Lane::of(&resource.resource_type()) == Lane::Artifact),
        )
    })
}

fn not_supported(message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::not_supported(), message.to_string())
}

/// The page a search asks for: `_offset`, and `_count` held to [`MAX_COUNT`].
/// A value that isn't a number is left for the search to refuse.
pub(super) fn requested_page(parameters: &ParsedParameters) -> (u64, u64) {
    let number = |name: &str| match parameters.get(name) {
        Some(ParsedParameter::Result(parameter)) => parameter
            .value
            .first()
            .and_then(|value| value.parse::<u64>().ok()),
        _ => None,
    };
    (
        number("_offset").unwrap_or(0),
        number("_count").map_or(DEFAULT_COUNT, |count| count.min(MAX_COUNT)),
    )
}

/// `parameters` asking for the page at `offset` of `count`.
pub(super) fn with_page(
    parameters: &ParsedParameters,
    offset: u64,
    count: u64,
) -> ParsedParameters {
    let result = |name: &str, value: u64| {
        ParsedParameter::Result(Parameter::from((name.to_string(), vec![value.to_string()])))
    };
    ParsedParameters::new(
        parameters
            .parameters()
            .iter()
            .filter(|parameter| !matches!(parameter.name(), "_offset" | "_count"))
            .cloned()
            .chain([result("_offset", offset), result("_count", count)])
            .collect(),
    )
}

fn search_bundle(response: FHIRResponse) -> Result<Bundle, OperationOutcomeError> {
    match response {
        FHIRResponse::Search(SearchResponse::Type(response)) => Ok(response.bundle),
        _ => Err(OperationOutcomeError::fatal(
            IssueType::exception(),
            "A type search answered something other than a search bundle.".to_string(),
        )),
    }
}

/// A release's definition as a search match in the project.
fn match_entry(
    fhir_api_root: &Url,
    resource: Resource,
) -> Result<BundleEntry, OperationOutcomeError> {
    Ok(BundleEntry {
        search: Some(BundleEntrySearch {
            mode: Some(SearchEntryMode::match_()),
            ..Default::default()
        }),
        ..to_bundle_entry(fhir_api_root, resource, None)?
    })
}

/// `bundle` with the release's matches after the project's, and their count
/// added to its total.
fn with_matches(mut bundle: Bundle, entries: Vec<BundleEntry>, matched: u64) -> Bundle {
    bundle.entry = Some(
        bundle
            .entry
            .take()
            .unwrap_or_default()
            .into_iter()
            .chain(entries)
            .collect(),
    );
    if let Some(total) = bundle.total.as_mut() {
        total.value = total.value.map(|total| total + matched);
    }
    bundle
}

/// The first `count` of `project` and `release` merged by `order`, each
/// already in order; the project's first where the two tie. Taking a prefix
/// of the merge needs only prefixes of the two, so the pages of a search
/// agree with each other.
fn merged<P, R>(
    project: Vec<(P, SortValues)>,
    release: Vec<(R, SortValues)>,
    order: impl Fn(&SortValues, &SortValues) -> std::cmp::Ordering,
    count: usize,
) -> Vec<Either<P, R>> {
    let mut project = project.into_iter().peekable();
    let mut release = release.into_iter().peekable();
    let mut merged = Vec::with_capacity(count);
    while merged.len() < count {
        let next = match (project.peek(), release.peek()) {
            (Some((_, left)), Some((_, right))) if order(left, right).is_gt() => {
                release.next().map(|(item, _)| Either::Release(item))
            }
            (Some(_), _) => project.next().map(|(item, _)| Either::Project(item)),
            (None, Some(_)) => release.next().map(|(item, _)| Either::Release(item)),
            (None, None) => None,
        };
        let Some(next) = next else { break };
        merged.push(next);
    }
    merged
}

enum Either<P, R> {
    Project(P),
    Release(R),
}

/// A type search of the project's definitions and the release's.
async fn search<'a, B: Backend>(
    state: &'a ClientState<B>,
    ctx: Arc<ServerCTX<B>>,
    search: FHIRSearchTypeRequest,
    next: Next<'a, B>,
) -> Result<FHIRResponse, OperationOutcomeError> {
    if ["_include", "_revinclude"]
        .iter()
        .any(|name| search.parameters.get(name).is_some())
    {
        return Err(not_supported(
            "A search of StructureDefinitions, ValueSets, CodeSystems or SearchParameters \
             can't include other resources.",
        ));
    }

    let release = ctx.fhir_version.release();
    // A filter or sort key only the project defines (its own SearchParameter,
    // `_list`), even beside the release's, searches the project alone: the
    // release's definitions aren't indexed by it, so none could match.
    if !by_release_parameters(release, &search.resource_type, &search.parameters) {
        return next
            .run(state, ctx, FHIRRequest::Search(SearchRequest::Type(search)))
            .await;
    }
    // Refused before the project's half runs.
    check_values(&search.parameters)?;
    let fhir_api_root = api_fhir_root_url(&state.config.api_uri, &ctx.tenant, &ctx.project)?;
    let bundle = match Sort::new(release, Some(&search.resource_type), &search.parameters)? {
        None => unsorted(state, &ctx, search, next, &fhir_api_root).await?,
        Some(sort) => sorted(state, &ctx, search, next, &fhir_api_root, &sort).await?,
    };
    Ok(FHIRResponse::Search(SearchResponse::Type(
        FHIRSearchTypeResponse { bundle },
    )))
}

/// The release's matches of `search`, with the page `offset` and `count`.
async fn release_matches<B: Backend>(
    ctx: &ServerCTX<B>,
    search: &FHIRSearchTypeRequest,
    offset: u64,
    count: u64,
) -> Result<Matches, OperationOutcomeError> {
    let request = SearchRequest::Type(FHIRSearchTypeRequest {
        resource_type: search.resource_type,
        parameters: with_page(&search.parameters, offset, count),
    });
    definitions(ctx.fhir_version.release())
        .matches(
            &ctx.fhir_version,
            &request,
            search_options(ctx, &request, None),
        )
        .await
}

/// The project's matches, then the release's. The release's share of the page
/// starts where the project's matches end, which takes a count of them only
/// when the page starts past them all.
async fn unsorted<'a, B: Backend>(
    state: &'a ClientState<B>,
    ctx: &Arc<ServerCTX<B>>,
    search: FHIRSearchTypeRequest,
    next: Next<'a, B>,
    fhir_api_root: &Url,
) -> Result<Bundle, OperationOutcomeError> {
    let (offset, count) = requested_page(&search.parameters);
    let run = |parameters: ParsedParameters| {
        FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: search.resource_type,
            parameters,
        }))
    };
    let bundle = search_bundle(
        next.run(state, ctx.clone(), run(search.parameters.clone()))
            .await?,
    )?;
    let shown = bundle.entry.as_ref().map_or(0, Vec::len) as u64;

    let project_total = if shown >= count {
        // A full page: the release's add only to the total.
        None
    } else if shown > 0 || offset == 0 {
        Some(offset + shown)
    } else {
        let counted = search_bundle(
            next.run(state, ctx.clone(), run(with_page(&search.parameters, 0, 0)))
                .await?,
        )?;
        Some(counted.total.and_then(|total| total.value).unwrap_or(0))
    };
    let found = match project_total {
        Some(total) => {
            release_matches(ctx, &search, offset.saturating_sub(total), count - shown).await?
        }
        None => release_matches(ctx, &search, 0, 0).await?,
    };

    let entries = found
        .entries
        .into_iter()
        .map(|found| match_entry(fhir_api_root, found.resource))
        .collect::<Result<_, _>>()?;
    Ok(with_matches(bundle, entries, found.total))
}

/// The project's matches and the release's merged in `sort`'s order: the
/// first `offset + count` of each, merged, and the page cut from that.
async fn sorted<'a, B: Backend>(
    state: &'a ClientState<B>,
    ctx: &Arc<ServerCTX<B>>,
    search: FHIRSearchTypeRequest,
    next: Next<'a, B>,
    fhir_api_root: &Url,
    sort: &Sort,
) -> Result<Bundle, OperationOutcomeError> {
    let (offset, count) = requested_page(&search.parameters);
    let reach = offset + count;
    if reach > MAX_COUNT {
        return Err(not_supported(&format!(
            "A sorted search of StructureDefinitions, ValueSets, CodeSystems or \
             SearchParameters reaches at most {MAX_COUNT} matches deep."
        )));
    }

    let mut bundle = search_bundle(
        next.run(
            state,
            ctx.clone(),
            FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
                resource_type: search.resource_type,
                parameters: with_page(&search.parameters, 0, reach),
            })),
        )
        .await?,
    )?;
    let release = ctx.fhir_version.release();
    let mut project = Vec::new();
    for entry in bundle.entry.take().unwrap_or_default() {
        let values = match entry.resource.as_deref() {
            Some(resource) => sort.values(release, resource).await?,
            None => SortValues::default(),
        };
        project.push((entry, values));
    }
    let found = release_matches(ctx, &search, 0, reach).await?;
    let release_found = found
        .entries
        .into_iter()
        .map(|found| (found.resource, found.sorted_by))
        .collect();

    let page = merged(
        project,
        release_found,
        |left, right| sort.compare(left, right),
        usize::try_from(reach).unwrap_or(usize::MAX),
    )
    .into_iter()
    .skip(usize::try_from(offset).unwrap_or(usize::MAX))
    .map(|item| match item {
        Either::Project(entry) => Ok(entry),
        Either::Release(resource) => match_entry(fhir_api_root, resource),
    })
    .collect::<Result<Vec<_>, OperationOutcomeError>>()?;
    bundle.entry = Some(Vec::new());
    Ok(with_matches(bundle, page, found.total))
}

impl<B: Backend> Middleware<B> for ReleaseDefinitions {
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        Box::pin(async move {
            match request {
                // Writes stay in the project, so they never change the
                // release's. A patch reads the resource from the project, so
                // a release's definition isn't found rather than patched.
                // Only the project's have versions.
                request @ (FHIRRequest::Delete(_)
                | FHIRRequest::Update(_)
                | FHIRRequest::Patch(_)
                | FHIRRequest::Create(_)
                | FHIRRequest::VersionRead(_)
                | FHIRRequest::History(
                    HistoryRequest::Instance(_) | HistoryRequest::Type(_),
                )) => next.run(state, ctx, request).await,
                FHIRRequest::Read(read) => {
                    let (resource_type, id) = (read.resource_type, read.id.clone());
                    let response = next
                        .run(state, ctx.clone(), FHIRRequest::Read(read))
                        .await?;
                    if let FHIRResponse::Read(FHIRReadResponse { resource: Some(_) }) = &response {
                        return Ok(response);
                    }
                    Ok(FHIRResponse::Read(FHIRReadResponse {
                        resource: definitions(ctx.fhir_version.release()).read(resource_type, &id),
                    }))
                }
                FHIRRequest::Search(SearchRequest::Type(type_search)) => {
                    search(state, ctx, type_search, next).await
                }
                _ => Err(OperationOutcomeError::fatal(
                    IssueType::exception(),
                    "A system-level request never reaches a release's definitions.".to_string(),
                )),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page_of(query: &str) -> (u64, u64) {
        requested_page(&ParsedParameters::try_from(query).unwrap())
    }

    #[test]
    fn a_page_defaults_and_is_held_to_the_largest() {
        assert_eq!(page_of(""), (0, DEFAULT_COUNT));
        assert_eq!(page_of("_offset=20&_count=5"), (20, 5));
        assert_eq!(page_of("_count=99999"), (0, MAX_COUNT));
        let paged = with_page(&ParsedParameters::try_from("url=x&_count=5").unwrap(), 3, 7);
        assert_eq!(requested_page(&paged), (3, 7));
        assert!(paged.get("url").is_some());
    }

    /// Merges two lists, each already in `_sort=birthdate`'s order.
    #[tokio::test]
    async fn a_merge_keeps_both_orders_and_puts_the_project_first_on_a_tie() {
        let sort = Sort::new(
            FHIRRelease::R4,
            Some(&haste_fhir_model::AnyResourceType::Patient),
            &ParsedParameters::try_from("_sort=birthdate").unwrap(),
        )
        .unwrap()
        .unwrap();
        let born = async |date: &str| {
            let patient = FHIRRelease::R4
                .parse_any_type(
                    format!(r#"{{"resourceType":"Patient","id":"x","birthDate":"{date}"}}"#)
                        .as_bytes(),
                )
                .unwrap();
            sort.values(FHIRRelease::R4, &patient).await.unwrap()
        };
        let project = vec![
            ("p1", born("1980").await),
            ("p2", born("1990").await),
            ("p3", born("2000").await),
        ];
        let release = vec![
            ("r1", born("1985").await),
            ("r2", born("1990").await),
            ("r3", born("2010").await),
        ];
        let order = |left: &SortValues, right: &SortValues| sort.compare(left, right);
        let names = |merged: Vec<Either<&'static str, &'static str>>| {
            merged
                .into_iter()
                .map(|item| match item {
                    Either::Project(name) | Either::Release(name) => name,
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(
            names(merged(project.clone(), release.clone(), order, 10)),
            ["p1", "r1", "p2", "r2", "p3", "r3"]
        );
        // A page needs only the first of each.
        assert_eq!(
            names(merged(
                project[..2].to_vec(),
                release[..2].to_vec(),
                order,
                3
            )),
            ["p1", "r1", "p2"]
        );
    }
}
