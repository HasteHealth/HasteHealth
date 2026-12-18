//! R4's `TestScript` read as the runner's [`TestScript`](crate::TestScript),
//! the runner's [`TestReport`](crate::TestReport) written as R4's, and
//! `TestScript`s generated from R4's examples.

use haste_fhir_model::{
    r4::generated::resources as r4,
    types::{FHIRString, Reference},
};

pub mod generate;

crate::script::conversions!(r4, R4, |report: &crate::TestReport| Box::new(Reference {
    reference: Some(Box::new(FHIRString {
        value: Some(format!(
            "TestScript/{}",
            report.script_id.as_deref().unwrap_or_default()
        )),
        ..Default::default()
    })),
    ..Default::default()
}));

#[cfg(test)]
mod tests {
    use crate::script::{ActionResult, Outcome, TestReport, TestScript};
    use haste_fhir_model::{
        FHIRRelease,
        terminology::{AssertOperatorCodes, ReportActionResultCodes, ReportResultCodes},
    };
    use serde_json::json;

    #[test]
    fn a_testscript_is_read_as_a_script() {
        let resource = FHIRRelease::R4
            .parse_any_type_value(json!({
                "resourceType": "TestScript",
                "id": "t",
                "url": "https://example.org/TestScript/t",
                "name": "T",
                "status": "active",
                "contained": [{ "resourceType": "Patient", "id": "p" }],
                "fixture": [{ "id": "f", "autocreate": false, "autodelete": false, "resource": { "reference": "#p" } }],
                "setup": { "action": [{ "operation": {
                    "type": { "code": "create" },
                    "resource": "Patient",
                    "encodeRequestUrl": true,
                    "sourceId": "f",
                    "responseId": "created"
                } }] },
                "test": [{ "action": [{ "assert": {
                    "response": "okay",
                    "operator": "equals",
                    "warningOnly": false
                } }] }],
                "teardown": { "action": [{ "operation": {
                    "type": { "code": "delete" },
                    "encodeRequestUrl": true,
                    "targetId": "created"
                } }] }
            }))
            .unwrap();
        let script = TestScript::try_from(resource).unwrap();

        assert_eq!(script.release, FHIRRelease::R4);
        assert_eq!(
            script.url.as_deref(),
            Some("https://example.org/TestScript/t")
        );
        assert_eq!(script.name.as_deref(), Some("T"));
        assert_eq!(script.contained[0].id().as_deref(), Some("p"));
        assert_eq!(script.fixture[0].id.as_deref(), Some("f"));

        let create = script.setup.unwrap()[0].operation.clone().unwrap();
        assert_eq!(create.type_.as_deref(), Some("create"));
        assert_eq!(create.resource.as_deref(), Some("Patient"));
        assert_eq!(create.source_id.as_deref(), Some("f"));
        assert_eq!(create.response_id.as_deref(), Some("created"));

        let assert = script.test.unwrap()[0][0].assert.clone().unwrap();
        assert_eq!(assert.response.as_deref(), Some("okay"));
        assert_eq!(assert.operator, Some(AssertOperatorCodes::equals()));

        let delete = &script.teardown.unwrap()[0];
        assert_eq!(delete.type_.as_deref(), Some("delete"));
        assert_eq!(delete.target_id.as_deref(), Some("created"));
    }

    #[test]
    fn another_resource_is_no_script() {
        let patient = FHIRRelease::R4
            .parse_any_type_value(json!({ "resourceType": "Patient" }))
            .unwrap();

        assert!(TestScript::try_from(patient).is_err());
    }

    #[test]
    fn a_report_is_written_as_r4s_test_report() {
        let outcome = |result, message: Option<&str>| Outcome {
            result,
            message: message.map(str::to_string),
        };
        let report = TestReport {
            id: Some("t".to_string()),
            extension: Vec::new(),
            result: ReportResultCodes::fail(),
            release: FHIRRelease::R4,
            script_id: Some("t".to_string()),
            script_url: Some("https://example.org/TestScript/t".to_string()),
            setup: Some(vec![ActionResult::Operation(outcome(
                ReportActionResultCodes::pass(),
                None,
            ))]),
            test: Some(vec![vec![ActionResult::Assert(outcome(
                ReportActionResultCodes::fail(),
                Some("expected 200"),
            ))]]),
            teardown: Some(vec![outcome(ReportActionResultCodes::pass(), None)]),
        };

        assert_eq!(
            serde_json::to_value(report.into_resource().unwrap()).unwrap(),
            json!({
                "resourceType": "TestReport",
                "id": "t",
                "status": "completed",
                "testScript": { "reference": "TestScript/t" },
                "result": "fail",
                "setup": { "action": [{ "operation": { "result": "pass" } }] },
                "test": [{ "action": [{ "assert": { "result": "fail", "message": "expected 200" } }] }],
                "teardown": { "action": [{ "operation": { "result": "pass" } }] }
            })
        );
    }
}
