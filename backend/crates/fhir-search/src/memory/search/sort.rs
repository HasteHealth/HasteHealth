//! `_sort` in memory, as the Postgres backend sorts: by a parameter's lowest
//! value (a date's or a quantity's start when ascending, its end when
//! descending), a resource without one last either way, at most
//! [`MAX_SORT_KEYS`] parameters, one named again ignored. Strings compare by
//! their bytes, where Postgres uses the database's collation.

use std::cmp::Ordering;

use haste_fhir_client::url::{Parameter, ParsedParameter, ParsedParameters};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource, terminology::SearchParamType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::FPEngine;

use super::{MemorySearchError, expression};
use crate::{
    MAX_SORT_KEYS, ResolvedParameter,
    indexing_conversion::{InsertableIndex, TokenIndex, to_insertable_index},
    memory::system_parameters,
    query::QueryBuildError,
};

/// One parameter a search sorts by.
#[derive(Clone, Copy)]
pub(super) struct SortKey {
    pub(super) definition: &'static ResolvedParameter,
    pub(super) descending: bool,
}

/// What a search's `_sort` orders by.
pub struct Sort {
    keys: Vec<SortKey>,
}

/// A value a resource sorts by.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum SortValue {
    Text(String),
    Number(f64),
    /// Milliseconds since the epoch.
    Instant(i64),
}

/// What one resource sorts by: a value per key, `None` where it has none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SortValues(pub(super) Vec<Option<SortValue>>);

impl Sort {
    /// The `_sort` of `parameters`, a search of `resource_type` (any type when
    /// `None`) in `release`. `None` when it names no parameter.
    ///
    /// # Errors
    ///
    /// A parameter the type lacks, one of a type that doesn't sort, or more
    /// than [`MAX_SORT_KEYS`].
    pub fn new(
        release: FHIRRelease,
        resource_type: Option<&AnyResourceType>,
        parameters: &ParsedParameters,
    ) -> Result<Option<Sort>, OperationOutcomeError> {
        let keys = parameters
            .parameters()
            .iter()
            .filter_map(|parameter| match parameter {
                ParsedParameter::Result(parameter) if parameter.name == "_sort" => Some(parameter),
                _ => None,
            })
            .try_fold(Vec::new(), |keys, parameter| {
                sorted_by(release, resource_type, keys, parameter)
            })?;
        Ok((!keys.is_empty()).then_some(Sort { keys }))
    }

    /// The values `resource` sorts by.
    ///
    /// # Errors
    ///
    /// When a parameter's expression fails on it.
    pub async fn values(
        &self,
        release: FHIRRelease,
        resource: &Resource,
    ) -> Result<SortValues, OperationOutcomeError> {
        let mut values = Vec::with_capacity(self.keys.len());
        for key in &self.keys {
            let found = FPEngine::new()
                .evaluate(expression(key.definition)?, vec![resource])
                .await
                .map_err(MemorySearchError::from)?;
            let index =
                to_insertable_index(release, key.definition, &found.iter().collect::<Vec<_>>())?;
            values.push(sort_value(&index, key.descending));
        }
        Ok(SortValues(values))
    }

    /// The order of two resources' values: by each key in turn.
    #[must_use]
    pub fn compare(&self, left: &SortValues, right: &SortValues) -> Ordering {
        compare(&self.keys, left, right)
    }
}

/// `keys` with one `_sort` parameter's added.
pub(super) fn sorted_by(
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    keys: Vec<SortKey>,
    parameter: &Parameter,
) -> Result<Vec<SortKey>, OperationOutcomeError> {
    parameter.value.iter().try_fold(keys, |mut keys, value| {
        let key = sort_key(release, resource_type, value)?;
        if keys
            .iter()
            .any(|earlier| std::ptr::eq(earlier.definition, key.definition))
        {
            return Ok(keys);
        }
        if keys.len() == MAX_SORT_KEYS {
            return Err(QueryBuildError::TooManySortParameters(MAX_SORT_KEYS).into());
        }
        keys.push(key);
        Ok(keys)
    })
}

/// One `_sort` value: `name` ascending, `-name` descending.
fn sort_key(
    release: FHIRRelease,
    resource_type: Option<&AnyResourceType>,
    value: &str,
) -> Result<SortKey, OperationOutcomeError> {
    let (name, descending) = match value.strip_prefix('-') {
        Some(name) => (name, true),
        None => (value, false),
    };
    let definition = system_parameters(release)
        .get(resource_type, name)
        .ok_or_else(|| QueryBuildError::MissingParameter(name.to_string()))?;
    let sortable = [
        SearchParamType::date(),
        SearchParamType::string(),
        SearchParamType::token(),
        SearchParamType::number(),
        SearchParamType::quantity(),
        SearchParamType::uri(),
    ];
    if !sortable.contains(&definition.search_parameter.type_) {
        return Err(QueryBuildError::UnsupportedSortParameter(name.to_string()).into());
    }
    expression(definition)?;
    Ok(SortKey {
        definition,
        descending,
    })
}

/// What a resource with `index` sorts by: its lowest value, of a range its
/// start ascending and its end descending.
pub(super) fn sort_value(index: &InsertableIndex, descending: bool) -> Option<SortValue> {
    match index {
        InsertableIndex::Date(ranges) => ranges
            .iter()
            .map(|range| if descending { range.end } else { range.start })
            .min()
            .map(SortValue::Instant),
        InsertableIndex::Quantity(ranges) => ranges
            .iter()
            .map(|range| {
                if descending {
                    range.end_value()
                } else {
                    range.start_value()
                }
            })
            .min_by(f64::total_cmp)
            .map(SortValue::Number),
        InsertableIndex::Number(numbers) => numbers
            .iter()
            .copied()
            .min_by(f64::total_cmp)
            .map(SortValue::Number),
        InsertableIndex::String(values) | InsertableIndex::URI(values) => {
            values.iter().min().cloned().map(SortValue::Text)
        }
        InsertableIndex::Token(tokens) => tokens
            .iter()
            .filter_map(TokenIndex::code)
            .min()
            .map(|code| SortValue::Text(code.to_string())),
        _ => None,
    }
}

/// `left` against `right` by each of `keys` in turn; a missing value last.
pub(super) fn compare(keys: &[SortKey], left: &SortValues, right: &SortValues) -> Ordering {
    keys.iter()
        .zip(left.0.iter().zip(&right.0))
        .map(|(key, pair)| match pair {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(left), Some(right)) if key.descending => order(right, left),
            (Some(left), Some(right)) => order(left, right),
        })
        .find(|ordering| ordering.is_ne())
        .unwrap_or(Ordering::Equal)
}

fn order(left: &SortValue, right: &SortValue) -> Ordering {
    match (left, right) {
        (SortValue::Text(left), SortValue::Text(right)) => left.cmp(right),
        (SortValue::Number(left), SortValue::Number(right)) => left.total_cmp(right),
        (SortValue::Instant(left), SortValue::Instant(right)) => left.cmp(right),
        // One parameter's values are all of one kind.
        _ => Ordering::Equal,
    }
}
