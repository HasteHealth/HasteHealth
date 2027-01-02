//! What a caller's access policies let a request read of each resource type
//! ([`ServerCTX::access_filters`](crate::fhir_client::ServerCTX::access_filters)), checked on a
//! resource already in hand: what an `_include` reads by id, a version history
//! returns, or `$everything` reads of the Patient itself. A search applies them
//! in its query instead, in one list with what the caller's scopes confine
//! the type to ([`with_scoped`]).

use std::sync::Arc;

use haste_fhir_model::AnyResourceType;
use haste_fhir_model::{FHIRRelease, Resource};
use haste_fhir_search::{AccessFilter, AnyOf, memory::search::satisfies};

/// The access filters a search of `resource_type` runs with: `scoped`, what
/// the caller's scopes confine the type to (its compartment, its granular
/// scopes), then `own`, those the request holds already. `own` as it is when
/// the scopes confine nothing, which is nearly every search.
pub(crate) fn with_scoped(
    resource_type: AnyResourceType,
    scoped: impl IntoIterator<Item = AnyOf>,
    own: &Arc<[AccessFilter]>,
) -> Arc<[AccessFilter]> {
    let mut scoped = scoped.into_iter().peekable();
    if scoped.peek().is_none() {
        return own.clone();
    }
    scoped
        .map(|permit| AccessFilter::permitting(resource_type, permit))
        .chain(own.iter().cloned())
        .collect()
}

/// Whether `filters` let a search of `resource_type` reach none of its rows.
pub(crate) fn hidden(filters: &[AccessFilter], resource_type: AnyResourceType) -> bool {
    AccessFilter::of(filters, &resource_type).any(AccessFilter::matches_nothing)
}

/// Whether `filters` let a search reach `resource`: for every filter of its
/// type, one of the permit branches and none of the deny branches, checked as
/// the search backends would. One that cannot be checked in hand (a chained
/// parameter, one of the project's own) is not reached.
pub(crate) async fn reaches(
    release: FHIRRelease,
    filters: &[AccessFilter],
    resource: &Resource,
) -> bool {
    let resource_type = resource.resource_type();
    for filter in AccessFilter::of(filters, &resource_type) {
        if !passes(release, filter, resource).await {
            return false;
        }
    }
    true
}

/// Whether `resource`, of `filter`'s type, is one of the rows it lets through.
async fn passes(release: FHIRRelease, filter: &AccessFilter, resource: &Resource) -> bool {
    let permitted = match &filter.permit {
        None => Ok(true),
        Some(permit) => satisfies(release, resource, permit).await,
    };
    let denied = if filter.deny.0.is_empty() {
        Ok(false)
    } else {
        satisfies(release, resource, &filter.deny).await
    };
    match (permitted, denied) {
        (Ok(permitted), Ok(denied)) => permitted && !denied,
        (Err(e), _) | (_, Err(e)) => {
            tracing::debug!(
                "an access filter cannot be checked in hand, so the resource is left out: {e}"
            );
            false
        }
    }
}

/// Of `resources`, those `filters` let a search reach, in order.
pub(crate) async fn reached<T>(
    release: FHIRRelease,
    filters: &[AccessFilter],
    resources: Vec<T>,
    resource: impl Fn(&T) -> &Resource,
) -> Vec<T> {
    if filters.is_empty() {
        return resources;
    }
    let mut kept = Vec::with_capacity(resources.len());
    for item in resources {
        if reaches(release, filters, resource(&item)).await {
            kept.push(item);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_client::url::{ParsedParameter, ParsedParameters};
    use haste_fhir_model::r4::generated::resources as r4;
    use haste_fhir_model::{
        r4::generated::resources::{Observation, Patient},
        types::{FHIRString, Reference},
    };
    use haste_fhir_search::{AllOf, AnyOf};

    fn any_of(query: &str) -> AnyOf {
        AnyOf(vec![AllOf(
            ParsedParameters::try_from(query)
                .unwrap()
                .owned_parameters()
                .into_iter()
                .map(|parameter| match parameter {
                    ParsedParameter::Resource(parameter) | ParsedParameter::Result(parameter) => {
                        parameter
                    }
                })
                .collect(),
        )])
    }

    fn observation(id: &str, patient: &str) -> Resource {
        Resource::R4(r4::Resource::Observation(Observation {
            id: Some(id.to_string()),
            subject: Some(Box::new(Reference {
                reference: Some(Box::new(FHIRString::from(format!("Patient/{patient}")))),
                ..Default::default()
            })),
            ..Default::default()
        }))
    }

    /// Patient A's Observations and not B's; Encounters none.
    fn filters() -> Vec<AccessFilter> {
        vec![
            AccessFilter {
                resource_type: AnyResourceType::Observation,
                permit: Some(any_of("patient=Patient/A,Patient/B")),
                deny: any_of("patient=Patient/B"),
            },
            AccessFilter {
                resource_type: AnyResourceType::Encounter,
                permit: Some(AnyOf(vec![])),
                deny: AnyOf(vec![]),
            },
        ]
    }

    /// A search runs with one list: what the caller's scopes confine the
    /// searched type to, then the request's own. With no scope filter it is
    /// the request's list itself, not a copy.
    #[test]
    fn a_scope_filter_is_one_more_access_filter() {
        let own: Arc<[AccessFilter]> = filters().into();

        let unscoped = with_scoped(AnyResourceType::Observation, None, &own);
        assert!(Arc::ptr_eq(&unscoped, &own));

        let compartment = any_of("patient=Patient/A");
        let granular = any_of("category=laboratory");
        let scoped = with_scoped(
            AnyResourceType::Observation,
            [compartment.clone(), granular.clone()],
            &own,
        );
        assert_eq!(
            scoped[..2],
            [
                AccessFilter::permitting(AnyResourceType::Observation, compartment),
                AccessFilter::permitting(AnyResourceType::Observation, granular),
            ]
        );
        assert_eq!(scoped[2..], own[..]);
    }

    #[tokio::test]
    async fn only_the_rows_a_search_could_reach_are_kept() {
        let patient = Resource::R4(r4::Resource::Patient(Patient {
            id: Some("A".to_string()),
            ..Default::default()
        }));
        let kept = reached(
            FHIRRelease::R4,
            &filters(),
            vec![
                observation("a", "A"),
                observation("b", "B"),
                observation("c", "C"),
                patient,
            ],
            |resource| resource,
        )
        .await;
        let ids: Vec<_> = kept
            .iter()
            .filter_map(|resource| resource.id().clone())
            .collect();
        // A type no constraint names is not narrowed.
        assert_eq!(ids, ["a", "A"]);

        assert!(hidden(&filters(), AnyResourceType::Encounter));
        assert!(!hidden(&filters(), AnyResourceType::Observation));
        assert!(!hidden(&filters(), AnyResourceType::Patient));
        // Listed twice, a type is held to both entries.
        let twice: Vec<AccessFilter> = filters()
            .into_iter()
            .chain([AccessFilter {
                resource_type: AnyResourceType::Observation,
                permit: Some(any_of("patient=Patient/C")),
                deny: AnyOf(vec![]),
            }])
            .collect();
        assert!(reaches(FHIRRelease::R4, &filters(), &observation("a", "A")).await);
        assert!(!reaches(FHIRRelease::R4, &twice, &observation("a", "A")).await);
        assert!(!reaches(FHIRRelease::R4, &twice, &observation("c", "C")).await);
        let none_and_some: Vec<AccessFilter> = filters()
            .into_iter()
            .chain([AccessFilter {
                resource_type: AnyResourceType::Encounter,
                permit: None,
                deny: AnyOf(vec![]),
            }])
            .rev()
            .collect();
        assert!(hidden(&none_and_some, AnyResourceType::Encounter));
        // Nothing narrows a caller without rows.
        assert_eq!(
            reached(
                FHIRRelease::R4,
                &[],
                vec![observation("b", "B")],
                |resource| { resource }
            )
            .await
            .len(),
            1
        );
    }
}
