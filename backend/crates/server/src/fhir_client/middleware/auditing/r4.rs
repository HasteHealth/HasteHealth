//! R4's AuditEvent.

use super::{Audit, Outcome};
use haste_fhir_model::{
    Resource,
    r4::{
        datetime::Instant,
        generated::{
            resources::{
                self as r4, AuditEvent, AuditEventAgent, AuditEventEntity, AuditEventEntityDetail,
                AuditEventEntityDetailValueTypeChoice, AuditEventSource,
            },
            terminology::AuditEventOutcome,
        },
    },
    types::{Coding, FHIRBoolean, FHIRInstant, FHIRString, FHIRUri, Reference},
};

fn coding(system: &str, code: Option<String>, display: &str) -> Coding {
    Coding {
        system: Some(Box::new(FHIRUri::from(system.to_string()))),
        code: code.map(|code| Box::new(code.into())),
        display: Some(Box::new(FHIRString::from(display.to_string()))),
        ..Default::default()
    }
}

fn detail(name: &str, value: String) -> AuditEventEntityDetail {
    AuditEventEntityDetail {
        type_: Box::new(FHIRString::from(name.to_string())),
        value: AuditEventEntityDetailValueTypeChoice::String(Box::new(FHIRString::from(value))),
        ..Default::default()
    }
}

fn reference(reference: String) -> Box<Reference> {
    Box::new(Reference {
        reference: Some(Box::new(FHIRString::from(reference))),
        ..Default::default()
    })
}

/// The AuditEvent recording `audit`, which ended as `outcome`.
pub(super) fn audit_event(audit: Audit, outcome: Outcome) -> Resource {
    let resource_reference = match (&audit.resource_type, &audit.resource_id) {
        (Some(resource_type), Some(id)) => Some(format!("{resource_type}/{id}")),
        (Some(resource_type), None) => Some(resource_type.clone()),
        _ => None,
    };

    let details = audit
        .details
        .into_iter()
        .map(|(name, value)| detail(name, value))
        .chain([
            detail("success", outcome.success.to_string()),
            detail("response_type", outcome.response_type),
            detail("failure_response_type", outcome.failure_type),
        ])
        .collect();

    Resource::from(r4::Resource::AuditEvent(AuditEvent {
        type_: Box::new(coding(
            "http://dicom.nema.org/resources/ontology/DCM",
            Some("110100".to_string()),
            "Application Activity",
        )),
        subtype: Some(vec![coding(
            "http://hl7.org/fhir/restful-interaction",
            Some(audit.subtype.to_string()),
            audit.subtype_display,
        )]),
        action: Some(audit.action),
        recorded: Box::new(FHIRInstant::from(Instant::Iso8601(audit.recorded))),
        outcome: Some(if outcome.success {
            AuditEventOutcome::v0()
        } else {
            AuditEventOutcome::v8()
        }),
        outcomeDesc: Some(Box::new(FHIRString::from(outcome.description))),
        agent: vec![AuditEventAgent {
            who: Some(reference(audit.agent)),
            altId: Some(Box::new(FHIRString::from(audit.agent_id))),
            requestor: Box::new(FHIRBoolean::from(true)),
            ..Default::default()
        }],
        source: AuditEventSource {
            site: Some(Box::new(FHIRString::from(audit.site))),
            observer: Box::new(Reference {
                reference: Some(Box::new(FHIRString::from(
                    "Device/haste-server".to_string(),
                ))),
                display: Some(Box::new(FHIRString::from("haste-server".to_string()))),
                ..Default::default()
            }),
            ..Default::default()
        },
        entity: Some(vec![AuditEventEntity {
            what: resource_reference.map(reference),
            name: audit.resource_id.map(|id| Box::new(FHIRString::from(id))),
            description: audit
                .resource_type
                .map(|resource_type| Box::new(FHIRString::from(resource_type))),
            detail: Some(details),
            ..Default::default()
        }]),
        ..Default::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::terminology::AuditEventAction;

    fn audit() -> Audit {
        Audit {
            action: AuditEventAction::r(),
            subtype: "history-instance",
            subtype_display: "instance history",
            resource_type: Some("Patient".to_string()),
            resource_id: Some("p1".to_string()),
            details: vec![("tracing_id", "t1".to_string())],
            agent: "Membership/m1".to_string(),
            agent_id: "m1".to_string(),
            site: "tenant/project".to_string(),
            recorded: chrono::Utc::now(),
        }
    }

    fn event(outcome: Outcome) -> AuditEvent {
        match audit_event(audit(), outcome) {
            Resource::R4(r4::Resource::AuditEvent(event)) => event,
            other => panic!("not an AuditEvent: {other:?}"),
        }
    }

    #[test]
    fn the_request_and_its_outcome_are_recorded() {
        let failed = event(Outcome {
            success: false,
            response_type: "failure".to_string(),
            failure_type: "forbidden".to_string(),
            description: "no".to_string(),
        });

        assert_eq!(failed.outcome, Some(AuditEventOutcome::v8()));
        let subtype = &failed.subtype.as_ref().unwrap()[0];
        assert_eq!(
            subtype.code.as_ref().and_then(|code| code.value.as_deref()),
            Some("history-instance")
        );
        let entity = &failed.entity.as_ref().unwrap()[0];
        assert_eq!(
            entity
                .what
                .as_ref()
                .and_then(|what| what.reference.as_ref())
                .and_then(|reference| reference.value.as_deref()),
            Some("Patient/p1")
        );
        let details = entity
            .detail
            .iter()
            .flatten()
            .map(|detail| detail.type_.value.as_deref().unwrap_or_default())
            .collect::<Vec<_>>();
        assert_eq!(
            details,
            [
                "tracing_id",
                "success",
                "response_type",
                "failure_response_type"
            ]
        );

        let succeeded = event(Outcome {
            success: true,
            response_type: "read".to_string(),
            failure_type: "none".to_string(),
            description: "ok".to_string(),
        });
        assert_eq!(succeeded.outcome, Some(AuditEventOutcome::v0()));
    }
}
