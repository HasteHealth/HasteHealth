//! The rows of each resource type a caller's access policies let a search reach
//! ([`ServerCTX::access_filters`](crate::fhir_client::ServerCTX::access_filters)), checked on a
//! resource already in hand: what an `_include` reads by id, a version history
//! returns, or `$everything` reads of the Patient itself. A search applies them
//! in its query instead.

use haste_fhir_model::AnyResourceType;
use haste_fhir_model::{FHIRRelease, Resource};
use haste_fhir_search::{AccessFilter, memory::search::satisfies};

/// Whether `filters` let a search of `resource_type` reach none of its rows.
pub(crate) fn hidden(filters: &[AccessFilter], resource_type: AnyResourceType) -> bool {
    AccessFilter::of(filters, &resource_type).is_some_and(AccessFilter::matches_nothing)
}

/// Whether `filters` let a search reach `resource`: one of the permit branches of
/// its type and none of the deny branches, checked as the search backends would.
/// One that cannot be checked in hand (a chained parameter, one of the project's
/// own) is not reached.
pub(crate) async fn reaches(
    release: FHIRRelease,
    filters: &[AccessFilter],
    resource: &Resource,
) -> bool {
    let Some(filter) = AccessFilter::of(filters, &resource.resource_type()) else {
        return true;
    };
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
            tracing::debug!("a resource's rows cannot be checked in hand, so it is left out: {e}");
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
