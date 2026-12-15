//! R4's `ImplementationGuide` recording an installed package.

use super::{Key, fhir_string, package_coding, record_id};
use haste_fhir_model::{
    Resource,
    r4::generated::resources::{
        self as r4, ImplementationGuide, ImplementationGuideDefinition,
        ImplementationGuideDefinitionResource,
        ImplementationGuideDefinitionResourceExampleTypeChoice, ImplementationGuideDependsOn,
    },
    terminology::{BoundCode, PublicationStatus},
    types::{FHIRBoolean, FHIRCanonical, FHIRId, FHIRMarkdown, FHIRUri, Meta, Reference},
};
use haste_fhir_package::Manifest;
use std::collections::HashMap;

/// The ImplementationGuide recording an installed package: the package's own
/// ImplementationGuide when it ships one, otherwise one made from its
/// package.json, listing the resources installed.
pub(super) fn package_record(
    manifest: &Manifest,
    own_guide: Option<Resource>,
    written: &[(Key, bool)],
    canonicals: &HashMap<String, String>,
) -> Resource {
    let own_guide = match own_guide {
        Some(Resource::R4(r4::Resource::ImplementationGuide(guide))) => Some(guide),
        _ => None,
    };
    let mut record = own_guide.unwrap_or_else(|| ImplementationGuide {
        url: Box::new(FHIRUri {
            value: Some(match &manifest.canonical {
                Some(canonical) => format!(
                    "{}/ImplementationGuide/{}",
                    canonical.trim_end_matches('/'),
                    manifest.name
                ),
                None => format!("urn:fhir-package:{}", manifest.name),
            }),
            ..Default::default()
        }),
        name: fhir_string(
            manifest
                .name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect::<String>(),
        ),
        status: PublicationStatus::active(),
        dependsOn: Some(
            manifest
                .dependencies
                .iter()
                .filter_map(|(name, version)| {
                    Some(ImplementationGuideDependsOn {
                        uri: Box::new(FHIRCanonical {
                            value: Some(canonicals.get(name)?.clone()),
                            ..Default::default()
                        }),
                        packageId: Some(Box::new(FHIRId {
                            value: Some(name.clone()),
                            ..Default::default()
                        })),
                        version: Some(fhir_string(version.clone())),
                        ..Default::default()
                    })
                })
                .collect::<Vec<_>>(),
        )
        .filter(|depends_on| !depends_on.is_empty()),
        ..Default::default()
    });

    record.id = Some(record_id(&manifest.name));
    record.meta = Some(Box::new(Meta {
        tag: Some(vec![package_coding(manifest)]),
        ..Default::default()
    }));
    record.text = None;
    record.manifest = None;
    record.packageId = Box::new(FHIRId {
        value: Some(manifest.name.clone()),
        ..Default::default()
    });
    record.version = Some(fhir_string(manifest.version.clone()));
    if record.title.is_none() {
        record.title = manifest.title.clone().map(fhir_string);
    }
    if record.description.is_none() {
        record.description = manifest.description.clone().map(|description| {
            Box::new(FHIRMarkdown {
                value: Some(description),
                ..Default::default()
            })
        });
    }
    if record.fhirVersion.is_empty() {
        record.fhirVersion = manifest
            .fhir_versions
            .iter()
            .filter_map(|version| BoundCode::new(version))
            .collect();
    }
    if record.fhirVersion.is_empty() {
        record.fhirVersion = BoundCode::new("4.0.1").into_iter().collect();
    }
    record.definition = if written.is_empty() {
        None
    } else {
        Some(ImplementationGuideDefinition {
            resource: written
                .iter()
                .map(
                    |((resource_type, id), example)| ImplementationGuideDefinitionResource {
                        reference: Box::new(Reference {
                            reference: Some(fhir_string(format!(
                                "{}/{id}",
                                resource_type.as_ref()
                            ))),
                            ..Default::default()
                        }),
                        example: Some(
                            ImplementationGuideDefinitionResourceExampleTypeChoice::Boolean(
                                Box::new(FHIRBoolean {
                                    value: Some(*example),
                                    ..Default::default()
                                }),
                            ),
                        ),
                        ..Default::default()
                    },
                )
                .collect(),
            ..Default::default()
        })
    };
    Resource::from(r4::Resource::ImplementationGuide(record))
}
