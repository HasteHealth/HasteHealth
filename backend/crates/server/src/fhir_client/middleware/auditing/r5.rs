//! R5's `AuditEvent`. R5 reshaped R4's: the event's kind is a `category` and
//! its interaction the `code`, the outcome a code and detail, and the source's
//! site a reference. R4's `agent.altId`, `entity.name` and
//! `entity.description` only repeated `who` and `what`, and R5 has none.

use super::{ACTIVITY, Audit, OBSERVER, Outcome, coding, reference};
use haste_fhir_model::{
    Resource,
    datetime::Instant,
    r5::generated::resources::{
        self as r5, AuditEvent, AuditEventAgent, AuditEventEntity, AuditEventEntityDetail,
        AuditEventEntityDetailValueTypeChoice, AuditEventOutcome, AuditEventSource,
    },
    types::{CodeableConcept, FHIRBoolean, FHIRInstant, FHIRString, Reference},
};

/// `issue-severity`, which R5 binds `outcome.code` to.
const ISSUE_SEVERITY: &str = "http://hl7.org/fhir/issue-severity";

fn concept(coding: haste_fhir_model::types::Coding) -> CodeableConcept {
    CodeableConcept {
        coding: Some(vec![coding]),
        ..Default::default()
    }
}

fn text(text: String) -> CodeableConcept {
    CodeableConcept {
        text: Some(Box::new(FHIRString::from(text))),
        ..Default::default()
    }
}

fn detail(name: &str, value: String) -> AuditEventEntityDetail {
    AuditEventEntityDetail {
        type_: Box::new(text(name.to_string())),
        value: AuditEventEntityDetailValueTypeChoice::String(Box::new(FHIRString::from(value))),
        ..Default::default()
    }
}

/// The `AuditEvent` recording `audit`, which ended as `outcome`.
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

    let (severity, severity_display) = if outcome.success {
        ("success", "Operation Successful")
    } else {
        ("error", "Error")
    };

    Resource::from(r5::Resource::AuditEvent(AuditEvent {
        category: Some(vec![concept(coding(
            ACTIVITY.0,
            Some(ACTIVITY.1.to_string()),
            ACTIVITY.2,
        ))]),
        code: Box::new(concept(coding(
            "http://hl7.org/fhir/restful-interaction",
            Some(audit.subtype.to_string()),
            audit.subtype_display,
        ))),
        action: Some(audit.action),
        recorded: Box::new(FHIRInstant::from(Instant::Iso8601(audit.recorded))),
        outcome: Some(AuditEventOutcome {
            code: Box::new(coding(
                ISSUE_SEVERITY,
                Some(severity.to_string()),
                severity_display,
            )),
            detail: Some(vec![text(outcome.description)]),
            ..Default::default()
        }),
        agent: vec![AuditEventAgent {
            who: reference(audit.agent),
            requestor: Some(Box::new(FHIRBoolean::from(true))),
            ..Default::default()
        }],
        source: AuditEventSource {
            site: Some(Box::new(Reference {
                display: Some(Box::new(FHIRString::from(audit.site))),
                ..Default::default()
            })),
            observer: Box::new(Reference {
                reference: Some(Box::new(FHIRString::from(OBSERVER.0.to_string()))),
                display: Some(Box::new(FHIRString::from(OBSERVER.1.to_string()))),
                ..Default::default()
            }),
            ..Default::default()
        },
        entity: Some(vec![AuditEventEntity {
            what: resource_reference.map(reference),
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

    fn event(success: bool) -> AuditEvent {
        let outcome = Outcome {
            success,
            response_type: if success { "read" } else { "failure" }.to_string(),
            failure_type: if success { "none" } else { "forbidden" }.to_string(),
            description: "why".to_string(),
        };
        match audit_event(audit(), outcome) {
            Resource::R5(r5::Resource::AuditEvent(event)) => event,
            other => panic!("not R5's AuditEvent: {other:?}"),
        }
    }

    fn code(coding: Option<&haste_fhir_model::types::Coding>) -> Option<&str> {
        coding?.code.as_ref()?.value.as_deref()
    }

    #[test]
    fn the_request_and_its_outcome_are_recorded_as_r5s() {
        let failed = event(false);
        let outcome = failed.outcome.as_ref().unwrap();
        assert_eq!(code(Some(&outcome.code)), Some("error"));
        assert_eq!(
            outcome.detail.as_ref().unwrap()[0]
                .text
                .as_ref()
                .unwrap()
                .value
                .as_deref(),
            Some("why")
        );
        assert_eq!(
            code(failed.code.coding.as_ref().and_then(|c| c.first())),
            Some("history-instance")
        );
        assert_eq!(
            failed.agent[0]
                .who
                .reference
                .as_ref()
                .unwrap()
                .value
                .as_deref(),
            Some("Membership/m1")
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
            .map(|detail| {
                detail
                    .type_
                    .text
                    .as_ref()
                    .unwrap()
                    .value
                    .as_deref()
                    .unwrap_or_default()
            })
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

        let succeeded = event(true);
        assert_eq!(
            code(
                succeeded
                    .outcome
                    .as_ref()
                    .map(|outcome| outcome.code.as_ref())
            ),
            Some("success")
        );
    }
}
