use std::sync::Arc;

use crate::{
    AccessFilter, AnyOf, DEFAULT_COUNT, MAX_COUNT, ParameterLevel, ResolvedParameter, SearchEntry,
    SearchOptions, SearchParameterResolve, SearchReturn,
    elastic_search::{
        DYNAMIC_PARAMETER_INDEX_FIELD, ElasticSearchResponse, SearchError,
        flatten_parameter_field_name, index_name,
    },
    query::{QueryBuildError, require_expression, type_filter, unapplied_filter, value::Values},
};
use elasticsearch::{Elasticsearch, SearchParts};
use haste_fhir_client::{
    request::SearchRequest,
    url::{Parameter, ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, terminology::IssueType};
use haste_fhir_model::{
    terminology::{BoundCode, SearchParamType},
    views::SearchParameterView,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use serde::{Deserialize, Serialize};
use serde_json::json;

mod clauses;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum SortDirection {
    Asc,
    Desc,
}

fn sort_build(
    search_param: &SearchParameterView,
    direction: &SortDirection,
) -> Result<serde_json::Value, QueryBuildError> {
    let url = search_param.url.value.clone().ok_or_else(|| {
        QueryBuildError::UnsupportedParameter(search_param.name.value.clone().unwrap_or_default())
    })?;
    let url = flatten_parameter_field_name(&url);

    let param_type = &search_param.type_;
    let ascending = matches!(direction, SortDirection::Asc);

    // (sort field, nested path). Periods and quantities sort by their start
    // ascending and their end descending.
    let (field, nested) = if param_type == &SearchParamType::date() {
        (
            format!("{url}.{}", if ascending { "start" } else { "end" }),
            true,
        )
    } else if param_type == &SearchParamType::quantity() {
        (
            format!(
                "{url}.{}",
                if ascending {
                    "start_value"
                } else {
                    "end_value"
                }
            ),
            true,
        )
    } else if param_type == &SearchParamType::token() {
        (format!("{url}.code"), true)
    } else if param_type == &SearchParamType::string()
        || param_type == &SearchParamType::number()
        || param_type == &SearchParamType::uri()
    {
        (url.clone(), false)
    } else {
        return Err(QueryBuildError::UnsupportedSortParameter(
            search_param.name.value.clone().unwrap_or_default(),
        ));
    };

    let order = if ascending { "asc" } else { "desc" };
    let mut sort = json!({ "order": order });
    if nested {
        sort["nested"] = json!({ "path": url });
    }
    Ok(json!({ field: sort }))
}

/// Matches documents where the parameter has at least one value. Token, date,
/// quantity and reference are nested objects; the rest are plain fields.
fn has_value(field: &str, param_type: &BoundCode<SearchParamType>) -> serde_json::Value {
    let nested = [
        SearchParamType::token(),
        SearchParamType::date(),
        SearchParamType::quantity(),
        SearchParamType::reference(),
    ]
    .contains(param_type);

    if nested {
        json!({ "nested": { "path": field, "query": { "match_all": {} } } })
    } else {
        json!({ "exists": { "field": field } })
    }
}

fn parameter_to_elasticsearch_clauses(
    release: FHIRRelease,
    parameter: &ResolvedParameter,
    parsed_parameter: &Parameter,
) -> Result<serde_json::Value, QueryBuildError> {
    let namespace = match parameter.level {
        ParameterLevel::System => None,
        ParameterLevel::Project => Some(DYNAMIC_PARAMETER_INDEX_FIELD),
    };
    let search_param = parameter.search_parameter.as_ref();
    let field = clauses::namespace_parameter(namespace, search_param);

    // `:not` and `:missing=true` are applied as a `must_not` around the whole
    // clause, outside any `nested` query. Negating inside `nested` would match
    // a resource if *any* of its values failed to match, and never match one
    // with no values at all.
    let (clause, negate) = match &Values::parse(release, parsed_parameter, &search_param.type_)? {
        Values::Missing(missing) => (has_value(&field, &search_param.type_), *missing),
        Values::String(values) => (clauses::string(&field, values)?, false),
        Values::Token(values) => clauses::token(&field, values)?,
        Values::Uri(values) => (clauses::uri(&field, values), false),
        Values::Reference(values) => (clauses::reference(&field, values)?, false),
        Values::Date(values) => (clauses::date(&field, values), false),
        Values::Number(values) => (clauses::number(&field, values), false),
        Values::Quantity(values) => (clauses::quantity(&field, values), false),
    };

    let clause = match parameter.level {
        ParameterLevel::System => clause,
        // The `url` match and the type-specific value match must both land
        // inside this one `nested` query's `bool.must`, so Elasticsearch
        // requires them to be satisfied by the *same* `dynamic_parameters`
        // entry rather than by any two entries independently.
        ParameterLevel::Project => {
            let url = search_param.url.value.as_deref().unwrap_or("");
            let url_field = format!("{DYNAMIC_PARAMETER_INDEX_FIELD}.url");
            json!({
                "nested": {
                    "path": DYNAMIC_PARAMETER_INDEX_FIELD,
                    "query": {
                        "bool": {
                            "must": [
                                { "term": { url_field: url } },
                                clause
                            ]
                        }
                    }
                }
            })
        }
    };

    Ok(if negate {
        json!({ "bool": { "must_not": [clause] } })
    } else {
        clause
    })
}

fn get_resource_type(request: &SearchRequest) -> Option<&AnyResourceType> {
    match request {
        SearchRequest::Type(type_search_request) => Some(&type_search_request.resource_type),
        SearchRequest::System(_) => None,
    }
}

fn get_parameters(request: &SearchRequest) -> &ParsedParameters {
    match request {
        SearchRequest::Type(type_search_request) => &type_search_request.parameters,
        SearchRequest::System(system_search_request) => &system_search_request.parameters,
    }
}

async fn build_elastic_search_query<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    request: &SearchRequest,
    options: Option<&SearchOptions>,
) -> Result<serde_json::Value, OperationOutcomeError> {
    let resource_type = get_resource_type(request);
    let parameters = get_parameters(request);

    let mut clauses = Vec::new();
    let mut state = ElasticSearchQueryState {
        max_count: get_max_count(options)?,
        offset: 0,
        show_total: false,
        sort: Vec::new(),
    };

    for parameter in parameters.parameters() {
        match parameter {
            ParsedParameter::Resource(resource_param) => {
                let clause = build_resource_clause(
                    &parameter_resolver,
                    tenant,
                    project,
                    release,
                    resource_type,
                    resource_param,
                )
                .await?;

                clauses.push(clause);
            }
            ParsedParameter::Result(result_param) => {
                handle_result_parameter(
                    &parameter_resolver,
                    tenant,
                    project,
                    release,
                    resource_type,
                    result_param,
                    &mut state,
                )
                .await?;
            }
        }
    }

    // `ANDed` with the client's parameters like any other clause, so nothing in
    // the URL can widen them.
    clauses.extend(
        added_clauses(
            &parameter_resolver,
            tenant,
            project,
            release,
            resource_type,
            options,
        )
        .await
        .map_err(|error| unapplied_filter(&error))?,
    );

    if let Some(types) = type_filter(release, request)? {
        let types = types.iter().map(AsRef::as_ref).collect::<Vec<&str>>();
        clauses.push(json!({ "terms": { "resource_type": types } }));
    }

    add_context_clauses(&mut clauses, resource_type, tenant, project);

    // `_count=0` asks only for the total.
    state.show_total |= state.max_count == 0;

    Ok(build_elastic_query(
        &clauses,
        state.max_count,
        state.show_total,
        state.offset,
        &state.sort,
    ))
}

fn get_max_count(options: Option<&SearchOptions>) -> Result<u64, OperationOutcomeError> {
    if let Some(count_limit) = options.as_ref().and_then(|o| o.count_limit) {
        if count_limit > MAX_COUNT {
            return Err(OperationOutcomeError::fatal(
                IssueType::too_costly(),
                "Count limit passed exceeds maxiumum allowed by ES".to_string(),
            ));
        }

        Ok(count_limit)
    } else {
        Ok(DEFAULT_COUNT)
    }
}

/// The clauses of what the server added to a search of `resource_type` (or of
/// every type) on the caller's behalf: its filters, and the rows of each type
/// the caller may see. A chained parameter is refused in any of them. The rows'
/// parameters are built as [`check_filter`] checks a constraint, so one a policy
/// could not have been kept with is refused here too.
async fn added_clauses<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    options: Option<&SearchOptions>,
) -> Result<Vec<serde_json::Value>, OperationOutcomeError> {
    let mut clauses = Vec::new();
    for any_of in options
        .map(|options| options.filters.as_slice())
        .unwrap_or_default()
    {
        clauses.push(
            any_of_clause(
                parameter_resolver,
                tenant,
                project,
                release,
                resource_type,
                any_of,
                false,
            )
            .await?,
        );
    }

    for filter in options
        .map(|options| &*options.access_filters)
        .unwrap_or_default()
    {
        match resource_type {
            Some(searched) if *searched != filter.resource_type => {}
            Some(_) => {
                clauses.push(
                    access_filter_clause(parameter_resolver, tenant, project, release, filter)
                        .await?,
                );
            }
            None => {
                let met =
                    access_filter_clause(parameter_resolver, tenant, project, release, filter)
                        .await?;
                let of_type = json!({ "term": { "resource_type": filter.resource_type.as_ref() } });
                clauses.push(json!({
                    "bool": {
                        "should": [
                            { "bool": { "must_not": [of_type] } },
                            { "bool": { "must": [of_type, met] } },
                        ],
                        "minimum_should_match": 1,
                    }
                }));
            }
        }
    }
    Ok(clauses)
}

/// What `filter` requires of a row of its type: one of the permit branches, and
/// none of the deny branches.
async fn access_filter_clause<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    filter: &AccessFilter,
) -> Result<serde_json::Value, OperationOutcomeError> {
    let resource_type = Some(&filter.resource_type);
    let permit = match &filter.permit {
        Some(permit) => {
            any_of_clause(
                parameter_resolver,
                tenant,
                project,
                release,
                resource_type,
                permit,
                true,
            )
            .await?
        }
        None => json!({ "match_all": {} }),
    };
    let deny = if filter.deny.0.is_empty() {
        Vec::new()
    } else {
        vec![
            any_of_clause(
                parameter_resolver,
                tenant,
                project,
                release,
                resource_type,
                &filter.deny,
                true,
            )
            .await?,
        ]
    };
    Ok(json!({ "bool": { "must": [permit], "must_not": deny } }))
}

/// `any_of`'s branches as a `bool.should` with one branch required, a branch
/// of several parameters as a `bool.must`. Empty matches nothing: a filter
/// with no branch must fail closed. A branch with no parameter matches
/// everything: nothing to match. Each parameter is built by [`filter_clause`],
/// `indexed_only` when it is a constraint's.
async fn any_of_clause<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    any_of: &AnyOf,
    indexed_only: bool,
) -> Result<serde_json::Value, OperationOutcomeError> {
    if any_of.0.is_empty() {
        return Ok(json!({ "match_none": {} }));
    }

    let mut branches = Vec::with_capacity(any_of.0.len());
    for branch in &any_of.0 {
        let mut conjuncts = Vec::with_capacity(branch.0.len());
        for param in &branch.0 {
            conjuncts.push(
                filter_clause(
                    parameter_resolver,
                    tenant,
                    project,
                    release,
                    resource_type,
                    param,
                    indexed_only,
                )
                .await?,
            );
        }
        branches.push(match conjuncts.len() {
            0 => json!({ "match_all": {} }),
            1 => conjuncts.remove(0),
            _ => json!({ "bool": { "must": conjuncts } }),
        });
    }

    Ok(json!({ "bool": { "should": branches, "minimum_should_match": 1 } }))
}

async fn build_resource_clause<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    resource_param: &Parameter,
) -> Result<serde_json::Value, OperationOutcomeError> {
    let parameter = parameter_resolver
        .by_name(
            release,
            tenant,
            project,
            resource_type,
            &resource_param.name,
        )
        .await?
        .ok_or_else(|| QueryBuildError::MissingParameter(resource_param.name.clone()))?;

    Ok(parameter_to_elasticsearch_clauses(
        release,
        &parameter,
        resource_param,
    )?)
}

/// Refuses `filter` unless every parameter of it is one a search of
/// `resource_type` can apply from the index: its clause is built as a search
/// builds it, and nothing is sent. See [`SearchEngine::check_filter`].
///
/// [`SearchEngine::check_filter`]: crate::SearchEngine::check_filter
pub async fn check_filter<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    resource_type: &AnyResourceType,
    filter: &AnyOf,
) -> Result<(), OperationOutcomeError> {
    for parameter in filter.0.iter().flat_map(|branch| &branch.0) {
        filter_clause(
            parameter_resolver,
            tenant,
            project,
            release,
            Some(resource_type),
            parameter,
            true,
        )
        .await?;
    }
    Ok(())
}

/// The clause of `parameter`, one of a filter's, on `resource_type`: refused
/// when the index cannot apply it as written. `indexed_only` refuses as well a
/// parameter nothing is indexed for, which would otherwise match nothing: a
/// constraint must be refused rather than hide nothing as a deny.
///
/// # Errors
///
/// The parameter is chained (a clause is built from a parameter's first link
/// alone, so a chain would be applied as a different search), is not one the
/// type has, has no expression when `indexed_only`, or has a modifier or value
/// this backend does not search.
async fn filter_clause<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    parameter: &Parameter,
    indexed_only: bool,
) -> Result<serde_json::Value, OperationOutcomeError> {
    if parameter.is_chained() {
        return Err(QueryBuildError::UnsupportedParameter(format!(
            "'{}' is chained, and this backend does not follow a chain",
            parameter.key()
        ))
        .into());
    }
    let resolved = parameter_resolver
        .by_name(release, tenant, project, resource_type, &parameter.name)
        .await?
        .ok_or_else(|| QueryBuildError::MissingParameter(parameter.name.clone()))?;
    if indexed_only {
        require_expression(&parameter.name, &resolved)?;
    }
    Ok(parameter_to_elasticsearch_clauses(
        release, &resolved, parameter,
    )?)
}

struct ElasticSearchQueryState {
    max_count: u64,
    offset: u64,
    show_total: bool,
    sort: Vec<serde_json::Value>,
}

async fn handle_result_parameter<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    result_param: &Parameter,
    state: &mut ElasticSearchQueryState,
) -> Result<(), OperationOutcomeError> {
    match result_param.name.as_str() {
        "_count" => {
            state.max_count = parse_count_parameter(result_param)?;
        }
        "_offset" => {
            state.offset = parse_offset_parameter(result_param)?;
        }
        "_total" => {
            state.show_total = parse_total_parameter(result_param)?;
        }
        "_sort" => {
            build_sort_parameters(
                parameter_resolver,
                tenant,
                project,
                release,
                resource_type,
                result_param,
                &mut state.sort,
            )
            .await?;
        }
        "_summary" | "_elements" | "_include" | "_revinclude" | "_type" | "_format" | "_pretty" => {
            // Handled in middleware, not in the ES query.
        }
        _ => {
            return Err(QueryBuildError::UnsupportedParameter(result_param.name.clone()).into());
        }
    }

    Ok(())
}

fn parse_count_parameter(result_param: &Parameter) -> Result<u64, OperationOutcomeError> {
    let count_parameter_string = result_param.value.first().ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::required(),
            format!("Missing parameter value: {}", result_param.name),
        )
    })?;

    count_parameter_string
        .parse::<u64>()
        .map(|count| count.min(MAX_COUNT))
        .map_err(|_| {
            OperationOutcomeError::fatal(
                IssueType::invalid(),
                format!("Invalid _count value: '{count_parameter_string}'. Make sure it's a positive number."),
            )
        })
}

fn parse_offset_parameter(result_param: &Parameter) -> Result<u64, OperationOutcomeError> {
    let offset_param_string = result_param.value.first().ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::required(),
            format!("Missing parameter value: {}", result_param.name),
        )
    })?;

    offset_param_string
        .parse::<u64>()
        .map(|offset| offset.min(i64::MAX.cast_unsigned()))
        .map_err(|_| {
            OperationOutcomeError::fatal(
                IssueType::invalid(),
                format!(
                    "Invalid _offset value: '{offset_param_string}'. Make sure it's a positive number."
                ),
            )
        })
}

fn parse_total_parameter(result_param: &Parameter) -> Result<bool, OperationOutcomeError> {
    match result_param
        .value
        .iter()
        .map(std::string::String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["none"] => Ok(false),
        ["accurate" | "estimate"] => Ok(true),
        _ => Err(QueryBuildError::InvalidParameterValue(result_param.name.clone()).into()),
    }
}

async fn build_sort_parameters<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    result_param: &Parameter,
    sort: &mut Vec<serde_json::Value>,
) -> Result<(), OperationOutcomeError> {
    for sort_param in &result_param.value {
        let parameter_name = sort_param.strip_prefix('-').unwrap_or(sort_param);

        let sort_direction = if sort_param.starts_with('-') {
            SortDirection::Desc
        } else {
            SortDirection::Asc
        };

        let parameter = parameter_resolver
            .by_name(release, tenant, project, resource_type, parameter_name)
            .await?
            .ok_or_else(|| QueryBuildError::MissingParameter(parameter_name.to_string()))?;

        sort.push(sort_build(
            parameter.search_parameter.as_ref(),
            &sort_direction,
        )?);
    }

    Ok(())
}

fn add_context_clauses(
    clauses: &mut Vec<serde_json::Value>,
    resource_type: Option<&AnyResourceType>,
    tenant: &TenantId,
    project: &ProjectId,
) {
    if let Some(resource_type) = resource_type {
        clauses.push(json!({
            "match": {
                "resource_type": resource_type.as_ref()
            }
        }));
    }

    clauses.push(json!({
        "match": {
            "tenant": tenant.as_ref()
        }
    }));

    // Allow Span of multiple projects for search.
    clauses.push(json!({
        "match": {
            "project": project.as_ref()
        }
    }));
}

fn build_elastic_query(
    clauses: &[serde_json::Value],
    max_count: u64,
    show_total: bool,
    offset: u64,
    sort: &[serde_json::Value],
) -> serde_json::Value {
    json!({
        // Read from doc values. `fields` would load and parse each hit's whole
        // `_source` to return these four keywords.
        "docvalue_fields": ["version_id", "id", "resource_type", "project"],
        // Nothing stored is read for a hit: not `_source`, and not `_id` or
        // `_routing`, which no caller uses.
        "stored_fields": "_none_",
        "size": max_count,
        "track_total_hits": show_total,
        "_source": false,
        "from": offset,
        "query": {
            "bool": {
                "filter": clauses
            }
        },
        "sort": sort,
    })
}

pub async fn execute_search<ParameterResolver: SearchParameterResolve>(
    es: Arc<Elasticsearch>,
    parameter_resolver: Arc<ParameterResolver>,
    tenant: &TenantId,
    project: &ProjectId,
    release: FHIRRelease,
    search_request: &SearchRequest,
    options: Option<&SearchOptions>,
) -> Result<SearchReturn, haste_fhir_operation_error::OperationOutcomeError> {
    let query = build_elastic_search_query(
        parameter_resolver.clone(),
        tenant,
        project,
        release,
        search_request,
        options,
    )
    .await?;

    let search_response = es
        .search(SearchParts::Index(&[index_name(release)]))
        .body(query)
        .send()
        .await
        .map_err(SearchError::from)?;

    if !search_response.status_code().is_success() {
        let response = Err(SearchError::ElasticSearchResponseError(
            search_response.status_code().as_u16(),
        )
        .into());

        return response;
    }

    let search_results = search_response
        .json::<ElasticSearchResponse>()
        .await
        .map_err(SearchError::from)?;

    Ok(SearchReturn {
        total: search_results.hits.total.as_ref().map(|t| t.value),
        entries: search_results
            .hits
            .hits
            .into_iter()
            .map(|mut hit| SearchEntry {
                id: hit.fields.id.pop().unwrap(),
                resource_type: hit.fields.resource_type.pop().unwrap(),
                version_id: hit.fields.version_id.pop().unwrap(),
                project: hit.fields.project.pop().unwrap(),
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hit's values come from doc values, and nothing stored is loaded.
    #[test]
    fn a_search_reads_hits_from_doc_values() {
        let query = build_elastic_query(&[], 50, false, 0, &[]);

        assert_eq!(
            query["docvalue_fields"],
            json!(["version_id", "id", "resource_type", "project"])
        );
        assert_eq!(query["stored_fields"], json!("_none_"));
        assert_eq!(query["_source"], json!(false));
        assert!(query.get("fields").is_none(), "{query}");
    }

    fn parameter(level: ParameterLevel, type_: &str) -> ResolvedParameter {
        let search_parameter = FHIRRelease::R4
            .parse_any_type_value(json!({
                "resourceType": "SearchParameter",
                "url": "http://example.org/SearchParameter/p",
                "name": "p",
                "code": "p",
                "status": "active",
                "description": "p",
                "base": ["Observation"],
                "type": type_,
                "expression": "Observation.code"
            }))
            .unwrap();
        let search_parameter = SearchParameterView::all_in(search_parameter).remove(0);
        ResolvedParameter::new(level, Arc::new(search_parameter))
    }

    fn parsed(modifier: Option<&str>, values: &[&str]) -> Parameter {
        Parameter {
            name: "p".to_string(),
            modifier: modifier.map(str::to_string),
            value: values.iter().map(|v| (*v).to_string()).collect(),
            chains: Vec::new(),
        }
    }

    fn clause(
        level: ParameterLevel,
        type_: &str,
        modifier: Option<&str>,
        values: &[&str],
    ) -> serde_json::Value {
        parameter_to_elasticsearch_clauses(
            FHIRRelease::R4,
            &parameter(level, type_),
            &parsed(modifier, values),
        )
        .expect("clause builds")
    }

    /// Negating inside `nested` matches a resource with any non-matching
    /// value; the negation must wrap the whole nested query.
    #[test]
    fn not_is_applied_outside_the_nested_query() {
        let query = clause(ParameterLevel::System, "token", Some("not"), &["s|A"]);
        let negated = &query["bool"]["must_not"][0];
        assert!(
            negated["bool"]["should"][0]["nested"].is_object(),
            "{query}"
        );
    }

    #[test]
    fn missing_is_applied_outside_the_dynamic_parameters_wrapper() {
        let query = clause(
            ParameterLevel::Project,
            "string",
            Some("missing"),
            &["true"],
        );
        let nested = &query["bool"]["must_not"][0]["nested"];
        assert_eq!(nested["path"], DYNAMIC_PARAMETER_INDEX_FIELD, "{query}");
        assert_eq!(
            nested["query"]["bool"]["must"][1]["exists"]["field"],
            "dynamic_parameters.value.string",
            "{query}"
        );
    }

    #[test]
    fn missing_false_on_a_nested_type_requires_a_nested_value() {
        let query = clause(
            ParameterLevel::System,
            "reference",
            Some("missing"),
            &["false"],
        );
        assert!(query["nested"]["query"]["match_all"].is_object(), "{query}");
    }

    /// `system|` once also required an empty code, so it matched nothing.
    #[test]
    fn a_trailing_pipe_matches_on_system_alone() {
        let query = clause(ParameterLevel::System, "token", None, &["http://sys|"]);
        let inner = &query["bool"]["should"][0]["nested"]["query"];
        assert!(
            inner["match"]
                .as_object()
                .unwrap()
                .keys()
                .all(|k| k.ends_with(".system")),
            "{query}"
        );
    }

    #[test]
    fn a_leading_pipe_requires_no_system() {
        let query = clause(ParameterLevel::System, "token", None, &["|code"]);
        let inner = &query["bool"]["should"][0]["nested"]["query"]["bool"];
        assert!(inner["must_not"][0]["exists"].is_object(), "{query}");
    }

    #[test]
    fn a_bare_quantity_value_matches_any_unit() {
        let query = clause(ParameterLevel::System, "quantity", None, &["70.2"]);
        let filter = query["bool"]["should"][0]["nested"]["query"]["bool"]["filter"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(filter.len(), 2, "only the value range: {query}");
    }

    #[test]
    fn unsupported_modifiers_are_rejected() {
        for (type_, modifier) in [("reference", "foo"), ("date", "exact"), ("number", "not")] {
            assert!(
                parameter_to_elasticsearch_clauses(
                    FHIRRelease::R4,
                    &parameter(ParameterLevel::System, type_),
                    &parsed(Some(modifier), &["1"]),
                )
                .is_err(),
                "{type_}:{modifier}"
            );
        }
    }

    /// `query`'s parameters as one branch of a filter on `resource_type`,
    /// checked over the system's own search parameters.
    async fn checked(
        resource_type: AnyResourceType,
        query: &str,
    ) -> Result<(), OperationOutcomeError> {
        let parameters = ParsedParameters::try_from(query)
            .expect("parses")
            .owned_parameters()
            .into_iter()
            .map(|parameter| match parameter {
                ParsedParameter::Resource(parameter) | ParsedParameter::Result(parameter) => {
                    parameter
                }
            })
            .collect();
        check_filter(
            crate::memory::system_parameters(FHIRRelease::R4),
            &TenantId::System,
            &ProjectId::System,
            FHIRRelease::R4,
            &resource_type,
            &AnyOf(vec![crate::AllOf(parameters)]),
        )
        .await
    }

    #[tokio::test]
    async fn a_filter_the_index_can_apply_is_accepted() {
        for (resource_type, query) in [
            (AnyResourceType::Encounter, "participant=Practitioner/p-1"),
            (AnyResourceType::Observation, "_security:not=R&status=final"),
            (AnyResourceType::Patient, "_id=a,b"),
        ] {
            assert!(
                checked(resource_type, query).await.is_ok(),
                "{query} is accepted"
            );
        }
    }

    #[tokio::test]
    async fn a_filter_the_index_cannot_apply_is_refused() {
        for (resource_type, query, reason) in [
            // Not a parameter of the type.
            (AnyResourceType::Patient, "nope=1", "'nope' not found"),
            // No expression, so nothing is indexed.
            (AnyResourceType::Patient, "_text=x", "nothing is indexed"),
            // Only the first link of a chain would be searched.
            (
                AnyResourceType::Observation,
                "subject.name=smith",
                "chained",
            ),
            (
                AnyResourceType::Observation,
                "patient:Patient.organization=Organization/o-1",
                "chained",
            ),
            // A modifier this backend does not search.
            (
                AnyResourceType::Patient,
                "general-practitioner:identifier=x|1",
                "modifier",
            ),
        ] {
            let error = checked(resource_type, query)
                .await
                .expect_err(query)
                .to_string();
            assert!(error.contains(reason), "{query}: {error}");
        }
    }

    /// A search of Observation narrowed to the rows `permit` and `deny` leave.
    async fn narrowed(
        permit: &str,
        deny: &str,
    ) -> Result<serde_json::Value, OperationOutcomeError> {
        let any_of = |query: &str| {
            AnyOf(vec![crate::AllOf(
                ParsedParameters::try_from(query)
                    .expect("parses")
                    .owned_parameters()
                    .into_iter()
                    .map(|parameter| match parameter {
                        ParsedParameter::Resource(parameter)
                        | ParsedParameter::Result(parameter) => parameter,
                    })
                    .collect(),
            )])
        };
        let options = SearchOptions {
            access_filters: vec![AccessFilter {
                resource_type: AnyResourceType::Observation,
                permit: Some(any_of(permit)),
                deny: any_of(deny),
            }]
            .into(),
            ..Default::default()
        };
        let request = SearchRequest::Type(haste_fhir_client::request::FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Observation,
            parameters: ParsedParameters::new(vec![]),
        });
        build_elastic_search_query(
            crate::memory::system_parameters(FHIRRelease::R4).clone(),
            &TenantId::System,
            &ProjectId::System,
            FHIRRelease::R4,
            &request,
            Some(&options),
        )
        .await
    }

    /// What the index can apply is applied: the deny as a `must_not`.
    #[tokio::test]
    async fn a_constraint_the_index_can_apply_narrows_the_search() {
        let query = narrowed("patient=Patient/a", "_security=R").await.unwrap();
        assert!(query.to_string().contains("must_not"), "{query}");
    }

    /// A constraint this backend cannot apply as written refuses the search,
    /// rather than running it as a different, wider one, and does not say why to
    /// the caller.
    #[tokio::test]
    async fn a_constraint_the_index_cannot_apply_refuses_the_search() {
        for (permit, deny) in [
            // A chain would be searched as its first link.
            (
                "patient=Patient/a",
                "patient:Patient.organization=Organization/o-1",
            ),
            // Nothing is indexed for `_text`, so a deny on it would hide nothing.
            ("patient=Patient/a", "_text=secret"),
            ("subject.name=smith", "_security=R"),
        ] {
            let error = narrowed(permit, deny).await.expect_err(deny).to_string();
            assert!(
                error.contains("cannot be applied by the search backend"),
                "{error}"
            );
            assert!(
                !error.contains("organization") && !error.contains("_text"),
                "{error}"
            );
        }
    }

    /// A scope's filter is refused when chained, since its first link alone
    /// would search other rows; one nothing is indexed for matches nothing, as
    /// it did, which only narrows a filter every row must match.
    #[tokio::test]
    async fn a_scope_filter_is_refused_only_when_chained() {
        let scoped = async |query: &str| {
            let options = SearchOptions {
                filters: vec![AnyOf(vec![crate::AllOf(
                    ParsedParameters::try_from(query)
                        .expect("parses")
                        .owned_parameters()
                        .into_iter()
                        .map(|parameter| match parameter {
                            ParsedParameter::Resource(parameter)
                            | ParsedParameter::Result(parameter) => parameter,
                        })
                        .collect(),
                )])],
                ..Default::default()
            };
            let request = SearchRequest::Type(haste_fhir_client::request::FHIRSearchTypeRequest {
                resource_type: AnyResourceType::Observation,
                parameters: ParsedParameters::new(vec![]),
            });
            build_elastic_search_query(
                crate::memory::system_parameters(FHIRRelease::R4).clone(),
                &TenantId::System,
                &ProjectId::System,
                FHIRRelease::R4,
                &request,
                Some(&options),
            )
            .await
        };
        assert!(scoped("subject.identifier=123").await.is_err());
        assert!(scoped("_text=x").await.is_ok());
        assert!(scoped("patient=Patient/a").await.is_ok());
    }

    /// A large set of values is one `terms` query per type, not one nested
    /// query per value, which would pass the limit on clauses in a query.
    #[test]
    fn a_large_set_of_values_is_one_terms_query_per_type() {
        let patients: Vec<String> = (0..10_000).map(|n| format!("Patient/p-{n}")).collect();
        let values: Vec<&str> = patients.iter().map(String::as_str).collect();
        let query = clause(ParameterLevel::System, "reference", None, &values);
        let text = query.to_string();
        assert_eq!(text.matches("\"nested\"").count(), 1, "one nested query");
        assert_eq!(text.matches("\"terms\"").count(), 1, "one terms query");

        let mixed = clause(
            ParameterLevel::System,
            "reference",
            None,
            &["Patient/a", "Patient/b", "Group/g", "c"],
        );
        let text = mixed.to_string();
        // The untyped id, the Patients and the Group.
        assert_eq!(text.matches("\"nested\"").count(), 3, "{text}");
        assert_eq!(text.matches("\"terms\"").count(), 1, "{text}");

        let codes = clause(
            ParameterLevel::System,
            "token",
            None,
            &["http://loinc.org|1", "http://loinc.org|2", "x"],
        );
        assert_eq!(codes.to_string().matches("\"terms\"").count(), 1, "{codes}");
    }
}
