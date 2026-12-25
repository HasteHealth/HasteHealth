//! Query-building pieces shared by the search backends: the error type, how a
//! parameter's values and modifier are read ([`value`]), and the page size.

pub mod value;

use crate::{DEFAULT_COUNT, MAX_COUNT, ResolvedParameter, SearchOptions};
use haste_fhir_client::{
    request::SearchRequest,
    url::{Parameter, ParsedParameter},
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, terminology::IssueType};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};

#[derive(OperationOutcomeError, Debug)]
pub enum QueryBuildError {
    #[error(
        code = "not-found",
        diagnostic = "Search parameter with name '{arg0}' not found.'"
    )]
    MissingParameter(String),
    #[error(code = "not-supported", diagnostic = "Unsupported parameter: '{arg0}'")]
    UnsupportedParameter(String),
    #[error(
        code = "not-supported",
        diagnostic = "Unsupported sorting parameter: '{arg0}'"
    )]
    UnsupportedSortParameter(String),
    #[error(
        code = "not-supported",
        diagnostic = "Unsupported modifier parameter: '{arg0}'"
    )]
    UnsupportedModifier(String),
    #[error(
        code = "invalid",
        diagnostic = "Modifier '{arg0}' does not apply to this search parameter type."
    )]
    InvalidModifier(String),
    #[error(
        code = "not-supported",
        diagnostic = "Parameter value '{arg0}' is not supported for this search type."
    )]
    UnsupportedParameterValue(String),
    #[error(code = "invalid", diagnostic = "Invalid parameter value: '{arg0}'")]
    InvalidParameterValue(String),
    #[error(code = "invalid", diagnostic = "Invalid date format: '{arg0}'")]
    InvalidDateFormat(String),
    #[error(
        code = "invalid",
        diagnostic = "A search sorts by at most {arg0} parameters."
    )]
    TooManySortParameters(usize),
    #[error(
        code = "invalid",
        diagnostic = "A search of these resources takes at most {arg0} parameter values in all."
    )]
    TooManyValues(usize),
    #[error(
        code = "invalid",
        diagnostic = "A value searched with ':above' has at most {arg0} '/'-separated segments."
    )]
    TooManyUriSegments(usize),
}

impl QueryBuildError {
    /// A modifier the specification defines that this backend doesn't search.
    #[must_use]
    pub fn unsupported_modifier(code: &str) -> Self {
        QueryBuildError::UnsupportedModifier(code.to_string())
    }
}

/// Refuses `parameter`, searched as `name`, when it has no expression. Nothing
/// is indexed for such a parameter, so a search on it matches nothing; a
/// filter checked before it is kept must be refused instead.
///
/// # Errors
///
/// The parameter has no expression.
pub fn require_expression(
    name: &str,
    parameter: &ResolvedParameter,
) -> Result<(), QueryBuildError> {
    let expression = parameter.search_parameter.expression.as_ref();
    match expression.and_then(|expression| expression.value.as_deref()) {
        Some(_) => Ok(()),
        None => Err(QueryBuildError::UnsupportedParameter(format!(
            "'{name}' has no expression, so nothing is indexed for it"
        ))),
    }
}

/// What a search answers when a filter the server added on the caller's behalf
/// (an access policy's constraint, a scope's filter) is one this backend cannot
/// apply as written: the search is refused rather than run without it or with
/// something else in its place. Why is logged, not answered, since it describes
/// the caller's access policy.
pub(crate) fn unapplied_filter(error: &OperationOutcomeError) -> OperationOutcomeError {
    tracing::warn!(%error, "a search filter added on the caller's behalf cannot be applied");
    OperationOutcomeError::error(
        IssueType::forbidden(),
        "An access restriction on this search cannot be applied by the search backend.".to_string(),
    )
}

/// The page size `options` allows: its limit, or the default.
///
/// # Errors
///
/// Returns an error for a limit above [`MAX_COUNT`].
pub(crate) fn max_count(options: Option<&SearchOptions>) -> Result<u64, OperationOutcomeError> {
    match options.and_then(|options| options.count_limit) {
        Some(limit) if limit > MAX_COUNT => Err(OperationOutcomeError::fatal(
            IssueType::too_costly(),
            "Count limit exceeds maximum allowed.".to_string(),
        )),
        Some(limit) => Ok(limit),
        None => Ok(DEFAULT_COUNT),
    }
}

/// A result parameter's single numeric value (`_count`, `_offset`).
///
/// # Errors
///
/// Returns an error when the value is missing or not a number.
pub(crate) fn parse_u64(parameter: &Parameter) -> Result<u64, OperationOutcomeError> {
    let value = parameter.value.first().ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::required(),
            format!("Missing parameter value: {}", parameter.name),
        )
    })?;
    value.parse().map_err(|_| {
        OperationOutcomeError::fatal(
            IssueType::invalid(),
            format!("Invalid {} value: '{value}'.", parameter.name),
        )
    })
}

/// The types a system-level search's `_type` restricts it to. `None` when the
/// search is at the type level or names no `_type`.
///
/// # Errors
///
/// Returns an error for a value that is not a resource type of `release`.
pub(crate) fn type_filter(
    release: FHIRRelease,
    request: &SearchRequest,
) -> Result<Option<Vec<AnyResourceType>>, QueryBuildError> {
    let SearchRequest::System(request) = request else {
        return Ok(None);
    };
    let Some(parameter) = request.parameters.get("_type") else {
        return Ok(None);
    };
    let (ParsedParameter::Result(parameter) | ParsedParameter::Resource(parameter)) = parameter;

    parameter
        .value
        .iter()
        .filter(|value| !value.is_empty())
        .map(|value| {
            AnyResourceType::parse(release, value)
                .map_err(|_| QueryBuildError::InvalidParameterValue(format!("_type={value}")))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_client::{
        request::{FHIRSearchSystemRequest, FHIRSearchTypeRequest},
        url::ParsedParameters,
    };

    fn system(query: &str) -> SearchRequest {
        SearchRequest::System(FHIRSearchSystemRequest {
            parameters: ParsedParameters::try_from(query).expect("query parses"),
        })
    }

    #[test]
    fn type_filter_reads_the_named_types() {
        assert_eq!(
            type_filter(FHIRRelease::R4, &system("_type=Patient,Observation")).expect("valid"),
            Some(vec![AnyResourceType::Patient, AnyResourceType::Observation])
        );
        assert_eq!(
            type_filter(FHIRRelease::R4, &system("_tag=x")).expect("valid"),
            None
        );
    }

    #[test]
    fn type_filter_refuses_an_unknown_type() {
        assert!(type_filter(FHIRRelease::R4, &system("_type=Patient,NotAType")).is_err());
    }

    /// R5 added `DeviceAssociation`, which is no type to an R4 search.
    #[test]
    fn type_filter_reads_a_type_of_the_searched_release() {
        let request = system("_type=DeviceAssociation");
        assert!(type_filter(FHIRRelease::R4, &request).is_err());
        assert_eq!(
            type_filter(FHIRRelease::R5, &request).expect("valid"),
            Some(vec![AnyResourceType::DeviceAssociation])
        );
    }

    #[test]
    fn type_filter_ignores_a_type_level_search() {
        let request = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type: AnyResourceType::Patient,
            parameters: ParsedParameters::try_from("_type=Observation").expect("query parses"),
        });
        assert_eq!(type_filter(FHIRRelease::R4, &request).expect("valid"), None);
    }
}
