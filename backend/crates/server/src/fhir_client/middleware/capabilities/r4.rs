//! R4's CapabilityStatement.

use super::{OperationEntry, ResourceEntry, Statement};
use haste_fhir_model::{
    Resource,
    r4::{
        datetime::DateTime,
        generated::{
            resources::{
                self as r4, CapabilityStatement, CapabilityStatementRest,
                CapabilityStatementRestInteraction, CapabilityStatementRestResource,
                CapabilityStatementRestResourceInteraction,
                CapabilityStatementRestResourceOperation,
                CapabilityStatementRestResourceSearchParam, CapabilityStatementRestSecurity,
            },
            terminology::ResourceTypes,
        },
    },
    terminology::{
        BoundCode, CapabilityStatementKind, FHIRVersion, IssueType, PublicationStatus,
        RestfulCapabilityMode, SystemRestfulInteraction, TypeRestfulInteraction, VersioningPolicy,
    },
    types::{FHIRBoolean, FHIRCanonical, FHIRCode, FHIRDateTime, FHIRMarkdown, FHIRString},
};
use haste_fhir_operation_error::OperationOutcomeError;

fn canonical(value: &str) -> FHIRCanonical {
    FHIRCanonical {
        value: Some(value.to_string()),
        ..Default::default()
    }
}

/// `name` is the code clients invoke it by (`$expand`), and `definition` points at
/// the OperationDefinition carrying its parameters.
fn operation(operation: &OperationEntry) -> CapabilityStatementRestResourceOperation {
    CapabilityStatementRestResourceOperation {
        name: Box::new(FHIRString {
            value: Some(operation.code.to_string()),
            ..Default::default()
        }),
        definition: Box::new(FHIRCanonical {
            value: operation.definition.map(str::to_string),
            ..Default::default()
        }),
        documentation: operation.documentation.map(|documentation| {
            Box::new(FHIRMarkdown {
                value: Some(documentation.to_string()),
                ..Default::default()
            })
        }),
        ..Default::default()
    }
}

fn resource(
    entry: &ResourceEntry,
) -> Result<CapabilityStatementRestResource, OperationOutcomeError> {
    Ok(CapabilityStatementRestResource {
        type_: BoundCode::<ResourceTypes>::new(entry.type_).ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                format!(
                    "Failed to parse resource type in capabilities generation: '{}'",
                    entry.type_
                ),
            )
        })?,
        profile: Some(Box::new(FHIRCanonical {
            value: entry.profile.map(str::to_string),
            ..Default::default()
        })),
        supportedProfile: entry
            .supported_profiles
            .map(|profiles| profiles.iter().map(|profile| canonical(profile)).collect()),
        searchParam: Some(
            entry
                .search_parameters
                .iter()
                .map(|sp| CapabilityStatementRestResourceSearchParam {
                    name: Box::new(FHIRString {
                        value: sp.code.value.clone(),
                        ..Default::default()
                    }),
                    definition: sp.url.value.clone().map(|v| {
                        Box::new(FHIRCanonical {
                            value: Some(v),
                            ..Default::default()
                        })
                    }),
                    type_: sp.type_.clone(),
                    documentation: Some(sp.description.clone()),
                    ..Default::default()
                })
                .collect(),
        ),
        interaction: Some(
            [
                TypeRestfulInteraction::read(),
                TypeRestfulInteraction::vread(),
                TypeRestfulInteraction::update(),
                TypeRestfulInteraction::patch(),
                TypeRestfulInteraction::delete(),
                TypeRestfulInteraction::search_type(),
                TypeRestfulInteraction::create(),
                TypeRestfulInteraction::history_instance(),
                TypeRestfulInteraction::history_type(),
            ]
            .into_iter()
            .map(|code| CapabilityStatementRestResourceInteraction {
                code,
                ..Default::default()
            })
            .collect(),
        ),
        versioning: Some(VersioningPolicy::versioned()),
        operation: Some(entry.operations.iter().map(operation).collect()),
        ..Default::default()
    })
}

/// The CapabilityStatement saying `statement`.
pub(super) fn capability_statement(
    statement: &Statement,
) -> Result<Resource, OperationOutcomeError> {
    Ok(Resource::from(r4::Resource::CapabilityStatement(
        CapabilityStatement {
            status: PublicationStatus::active(),
            kind: CapabilityStatementKind::capability(),
            date: Box::new(FHIRDateTime {
                value: Some(DateTime::Year(2025)),
                ..Default::default()
            }),
            format: vec![FHIRCode {
                value: Some("application/fhir+json".to_string()),
                ..Default::default()
            }],
            fhirVersion: FHIRVersion::v401(),
            rest: Some(vec![CapabilityStatementRest {
                mode: RestfulCapabilityMode::server(),
                security: Some(CapabilityStatementRestSecurity {
                    cors: Some(Box::new(FHIRBoolean {
                        value: Some(true),
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                resource: Some(
                    statement
                        .resources
                        .iter()
                        .map(resource)
                        .collect::<Result<Vec<_>, _>>()?,
                ),
                // Interactions on the base URL itself; each resource type lists
                // its own above.
                interaction: Some(
                    [
                        SystemRestfulInteraction::transaction(),
                        SystemRestfulInteraction::batch(),
                        SystemRestfulInteraction::search_system(),
                        SystemRestfulInteraction::history_system(),
                    ]
                    .into_iter()
                    .map(|code| CapabilityStatementRestInteraction {
                        code,
                        ..Default::default()
                    })
                    .collect(),
                ),
                operation: Some(statement.system_operations.iter().map(operation).collect()),
                ..Default::default()
            }]),
            ..Default::default()
        },
    )))
}
