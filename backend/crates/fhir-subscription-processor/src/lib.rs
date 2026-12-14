use std::sync::Arc;

use haste_fhir_client::url::{ParsedParameter, ParsedParameters};
use haste_fhir_model::r4::generated::resources::Subscription;
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource, terminology::IssueType};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhir_search::{
    ResolvedParameter, SearchParameterResolve,
    indexing_conversion::{self, InsertableIndex},
};
use haste_jwt::{ProjectId, TenantId};

pub mod traits;

#[derive(OperationOutcomeError, Debug)]
pub enum SubscriptionFilterError {
    #[fatal(
        code = "exception",
        diagnostic = "Failed to evaluate fhirpath expression."
    )]
    FHIRPathError(#[from] haste_fhirpath::FHIRPathError),
}

#[allow(dead_code)]
pub struct SubscriptionParameter {
    parameter: ResolvedParameter,
    fp_extract_expression: String,
    value: Vec<String>,
    modifier: Option<String>,
}

pub enum SubscriptionTrigger {
    // Based around simple Subscription.criteria.
    QueryFilter {
        resource_type: AnyResourceType,
        parameters: Vec<SubscriptionParameter>,
    },
    // This could come from a subscriptiontopic which
    // allows arbitrary FHIRPath expressions, or from more complex criteria in the future.
    FHIRPathFilter {
        expression: String,
    },
}

/// In memory representation of a subscription filter.
/// This is what we will use to evaluate whether a given subscription matches an incoming event.
#[allow(dead_code)]
pub struct MemorySubscriptionFilter {
    fp_engine: haste_fhirpath::FPEngine,
    /// The FHIR release of the project the subscription is in.
    release: FHIRRelease,
    triggers: Vec<SubscriptionTrigger>,
}

impl MemorySubscriptionFilter {
    /// Creates a [`MemorySubscriptionFilter`] from a subscription.
    ///
    /// Resolves and validates the search parameters specified in the subscription
    /// criteria and constructs the corresponding FHIRPath-based filter.
    ///
    /// # Errors
    ///
    /// Returns an [`OperationOutcomeError`](struct@OperationOutcomeError) if:
    /// - the subscription criteria has an invalid format;
    /// - the criteria contains an invalid resource type;
    /// - a search parameter cannot be resolved for the resource type;
    /// - a chained search parameter is used;
    /// - a resolved search parameter does not have a `FHIRPath` expression;
    /// - an unsupported result parameter is present in the criteria; or
    /// - the subscription does not contain criteria.
    ///
    /// # Arguments
    ///
    /// * `release` - The FHIR release of the project owning the subscription.
    /// * `tenant_id` - The tenant owning the subscription.
    /// * `project_id` - The project owning the subscription.
    /// * `resolver` - Resolver used to look up search parameters.
    /// * `value` - The subscription from which to construct the filter.
    pub async fn new<Resolver: SearchParameterResolve>(
        release: FHIRRelease,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resolver: Arc<Resolver>,
        value: Subscription,
    ) -> Result<Self, OperationOutcomeError> {
        if let Some(criteria) = value.criteria.value {
            let criteria_pieces = criteria.split('?').collect::<Vec<_>>();
            let [path, parameters] = criteria_pieces.as_slice() else {
                return Err(OperationOutcomeError::error(
                    IssueType::exception(),
                    "Invalid subscription criteria format".to_string(),
                ));
            };

            let resource_type = AnyResourceType::parse(release, path).map_err(|_| {
                OperationOutcomeError::error(
                    IssueType::exception(),
                    "Invalid resource type".to_string(),
                )
            })?;

            let parsed_parameters = ParsedParameters::try_from(*parameters)?;
            let mut subscription_parsed_parameters = vec![];

            for parameter in parsed_parameters.owned_parameters() {
                match parameter {
                    ParsedParameter::Resource(resource_param) => {
                        let Some(parameter) = resolver
                            .by_name(
                                release,
                                tenant_id,
                                project_id,
                                Some(&resource_type),
                                &resource_param.name,
                            )
                            .await?
                        else {
                            return Err(OperationOutcomeError::error(
                                IssueType::exception(),
                                format!(
                                    "Invalid search parameter in subscription criteria: {}",
                                    resource_param.name
                                ),
                            ));
                        };

                        if resource_param.is_chained() {
                            return Err(OperationOutcomeError::error(
                                IssueType::exception(),
                                format!(
                                    "Chained parameters are not supported in subscription criteria: {}",
                                    resource_param.name
                                ),
                            ));
                        }

                        let Some(fp_expression) = parameter
                            .search_parameter
                            .expression
                            .as_ref()
                            .and_then(|expr| expr.value.as_ref())
                        else {
                            return Err(OperationOutcomeError::error(
                                IssueType::exception(),
                                format!(
                                    "Search parameter does not have an expression: {}",
                                    resource_param.name
                                ),
                            ));
                        };

                        subscription_parsed_parameters.push(SubscriptionParameter {
                            parameter: parameter.clone(),
                            fp_extract_expression: fp_expression.clone(),
                            value: resource_param.value,
                            modifier: resource_param.modifier,
                        });
                    }
                    ParsedParameter::Result(result_param) => {
                        return Err(OperationOutcomeError::error(
                            IssueType::exception(),
                            format!(
                                "Unsupported parameter in subscription criteria: {}",
                                result_param.name
                            ),
                        ));
                    }
                }
            }

            Ok(MemorySubscriptionFilter {
                release,
                fp_engine: haste_fhirpath::FPEngine::new(),
                triggers: vec![SubscriptionTrigger::QueryFilter {
                    resource_type,
                    parameters: subscription_parsed_parameters,
                }],
            })
        } else {
            Err(OperationOutcomeError::error(
                IssueType::exception(),
                "SubscriptionFilter conversion not implemented".to_string(),
            ))
        }
    }
}

async fn fits_subscription_parameter(
    fp_engine: &haste_fhirpath::FPEngine,
    release: FHIRRelease,
    subscription_parameter: &SubscriptionParameter,
    resource: &Resource,
) -> Result<bool, OperationOutcomeError> {
    let result = fp_engine
        .evaluate(
            &subscription_parameter.fp_extract_expression,
            vec![resource],
        )
        .await
        .map_err(SubscriptionFilterError::from)?;

    let conversions = indexing_conversion::to_insertable_index(
        release,
        &subscription_parameter.parameter,
        &result.iter().collect::<Vec<_>>(),
    )?;

    match conversions {
        InsertableIndex::String(resource_values) => {
            Ok(resource_values.iter().any(|resource_value| {
                subscription_parameter
                    .value
                    .iter()
                    .any(|v| resource_value.to_lowercase().starts_with(&v.to_lowercase()))
            }))
        }
        InsertableIndex::Number(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Number search parameters are not supported in subscription criteria".to_string(),
        ))?,
        InsertableIndex::URI(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "URI search parameters are not supported in subscription criteria".to_string(),
        ))?,
        InsertableIndex::Token(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Token search parameters are not supported in subscription criteria".to_string(),
        ))?,
        InsertableIndex::Date(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Date search parameters are not supported in subscription criteria".to_string(),
        ))?,

        InsertableIndex::Reference(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Reference search parameters are not supported in subscription criteria".to_string(),
        ))?,
        InsertableIndex::Quantity(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Quantity search parameters are not supported in subscription criteria".to_string(),
        ))?,
        InsertableIndex::DynamicParameters(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Dynamic search parameters are not supported in subscription criteria".to_string(),
        ))?,

        InsertableIndex::Composite(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Composite search parameters are not supported in subscription criteria".to_string(),
        ))?,
        InsertableIndex::Special(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Special search parameters are not supported in subscription criteria".to_string(),
        ))?,
        InsertableIndex::Meta(_) => Err(OperationOutcomeError::error(
            IssueType::exception(),
            "Meta search parameters are not supported in subscription criteria".to_string(),
        ))?,
    }
}

impl traits::SubscriptionFilter for MemorySubscriptionFilter {
    async fn matches(&self, resource: &Resource) -> Result<bool, OperationOutcomeError> {
        let resource_resource_type = resource.resource_type();

        if let Some(trigger) = self.triggers.first() {
            match trigger {
                SubscriptionTrigger::QueryFilter {
                    resource_type,
                    parameters,
                } => {
                    if *resource_type != resource_resource_type {
                        return Ok(false);
                    }

                    for sub_parameter in parameters {
                        let fits_criteria = fits_subscription_parameter(
                            &self.fp_engine,
                            self.release,
                            sub_parameter,
                            resource,
                        )
                        .await?;
                        if !fits_criteria {
                            return Ok(false);
                        }
                    }

                    return Ok(true);
                }
                SubscriptionTrigger::FHIRPathFilter { .. } => {
                    Err(OperationOutcomeError::error(
                        IssueType::exception(),
                        "FHIRPathFilter triggers are not yet supported".to_string(),
                    ))?;
                }
            }
        }

        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use haste_fhir_model::r4::generated::resources as r4;
    use haste_fhir_model::r4::generated::{
        resources::Patient,
        types::{FHIRString, HumanName},
    };
    use haste_fhir_search::memory::SystemParameters;

    use crate::traits::SubscriptionFilter;

    use super::*;

    #[tokio::test]
    async fn quick_test_derive() {
        let subscription = Subscription {
            criteria: Box::new(FHIRString {
                value: Some("Patient?name=Smith".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let resolver = Arc::new(SystemParameters);

        let sub_filter = MemorySubscriptionFilter::new(
            FHIRRelease::R4,
            &TenantId::System,
            &ProjectId::System,
            resolver,
            subscription,
        )
        .await
        .unwrap();

        assert_eq!(sub_filter.triggers.len(), 1);

        match &sub_filter.triggers[0] {
            SubscriptionTrigger::QueryFilter {
                resource_type,
                parameters,
            } => {
                assert_eq!(resource_type, &AnyResourceType::Patient);
                assert_eq!(parameters[0].fp_extract_expression, "Patient.name");
                assert_eq!(parameters[0].value, vec!["Smith".to_string()]);
            }
            SubscriptionTrigger::FHIRPathFilter { .. } => panic!("Expected QueryFilter trigger"),
        }
    }

    #[tokio::test]
    async fn modifier_check() {
        let subscription = Subscription {
            criteria: Box::new(FHIRString {
                value: Some("Observation?category:missing=true".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let resolver = Arc::new(SystemParameters);
        let sub_filter = MemorySubscriptionFilter::new(
            FHIRRelease::R4,
            &TenantId::System,
            &ProjectId::System,
            resolver,
            subscription,
        )
        .await
        .unwrap();

        assert_eq!(sub_filter.triggers.len(), 1);

        match &sub_filter.triggers[0] {
            SubscriptionTrigger::QueryFilter {
                resource_type,
                parameters,
            } => {
                assert_eq!(resource_type, &AnyResourceType::Observation);
                assert_eq!(parameters[0].fp_extract_expression, "Observation.category");
                assert_eq!(parameters[0].value, vec!["true".to_string()]);
                assert_eq!(parameters[0].modifier, Some("missing".to_string()));
            }
            SubscriptionTrigger::FHIRPathFilter { .. } => panic!("Expected QueryFilter trigger"),
        }
    }

    #[tokio::test]
    async fn test_run_fhirpath() {
        let resolver = Arc::new(SystemParameters);
        let sub_filter = MemorySubscriptionFilter::new(
            FHIRRelease::R4,
            &TenantId::System,
            &ProjectId::System,
            resolver.clone(),
            Subscription {
                criteria: Box::new(FHIRString {
                    value: Some("Patient?name=Smith".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let patient = Resource::R4(r4::Resource::Patient(Patient {
            name: Some(vec![HumanName {
                family: Some(Box::new(FHIRString {
                    value: Some("Smith".to_string()),
                    ..Default::default()
                })),
                ..Default::default()
            }]),
            ..Default::default()
        }));

        assert!(sub_filter.matches(&patient).await.unwrap());

        let sub_filter_partial = MemorySubscriptionFilter::new(
            FHIRRelease::R4,
            &TenantId::System,
            &ProjectId::System,
            resolver.clone(),
            Subscription {
                criteria: Box::new(FHIRString {
                    value: Some("Patient?name=Sm".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        assert!(sub_filter_partial.matches(&patient).await.unwrap());

        let sub_filter_casing = MemorySubscriptionFilter::new(
            FHIRRelease::R4,
            &TenantId::System,
            &ProjectId::System,
            resolver.clone(),
            Subscription {
                criteria: Box::new(FHIRString {
                    value: Some("Patient?name=sm".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        assert!(sub_filter_casing.matches(&patient).await.unwrap());

        let patient = Resource::R4(r4::Resource::Patient(Patient {
            name: Some(vec![HumanName {
                family: Some(Box::new(FHIRString {
                    value: Some("NotSmith".to_string()),
                    ..Default::default()
                })),
                ..Default::default()
            }]),
            ..Default::default()
        }));

        assert!(!sub_filter.matches(&patient).await.unwrap());
    }
}
