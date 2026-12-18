//! R5's `TestScript` read as the runner's [`TestScript`](crate::TestScript),
//! and the runner's [`TestReport`](crate::TestReport) written as R5's.

use haste_fhir_model::{r5::generated::resources as r5, types::FHIRCanonical};

// `testScript` is required and `TestScript.url` is not: a script without one
// is named by id.
crate::script::conversions!(r5, R5, |report: &crate::TestReport| Box::new(
    FHIRCanonical {
        value: Some(
            report
                .script_url
                .clone()
                .unwrap_or_else(|| report.script_by_id())
        ),
        ..Default::default()
    }
));

#[cfg(test)]
mod tests {
    use crate::script::{ActionResult, Outcome, TestReport, TestScript};
    use haste_fhir_model::{
        FHIRRelease,
        terminology::{ReportActionResultCodes, ReportResultCodes},
    };
    use serde_json::json;

    /// R5 types `resource` as a `uri` and has its own `response` codes.
    #[test]
    fn a_testscript_is_read_as_a_script() {
        let resource = FHIRRelease::R5
            .parse_any_type_value(json!({
                "resourceType": "TestScript",
                "id": "t",
                "name": "T",
                "status": "active",
                "setup": { "action": [{ "operation": {
                    "type": { "code": "search" },
                    "resource": "Patient",
                    "encodeRequestUrl": true,
                    "params": "?name=x"
                } }] },
                "test": [{ "action": [{ "assert": {
                    "resource": "Bundle",
                    "response": "badRequest",
                    "stopTestOnFail": false,
                    "warningOnly": false
                } }] }]
            }))
            .unwrap();
        let script = TestScript::try_from(resource).unwrap();

        assert_eq!(script.release, FHIRRelease::R5);
        assert_eq!(script.url, None);
        let search = script.setup.unwrap()[0].operation.clone().unwrap();
        assert_eq!(search.type_.as_deref(), Some("search"));
        assert_eq!(search.resource.as_deref(), Some("Patient"));
        assert_eq!(search.params.as_deref(), Some("?name=x"));
        let assert = script.test.unwrap()[0][0].assert.clone().unwrap();
        assert_eq!(assert.resource.as_deref(), Some("Bundle"));
        assert_eq!(assert.response.as_deref(), Some("badRequest"));
    }

    /// R5's report names its script by `url`.
    #[test]
    fn a_report_is_written_as_r5s_test_report() {
        let report = TestReport {
            id: Some("t".to_string()),
            extension: Vec::new(),
            result: ReportResultCodes::pass(),
            release: FHIRRelease::R5,
            script_id: Some("t".to_string()),
            script_url: Some("https://example.org/TestScript/t".to_string()),
            setup: None,
            test: Some(vec![vec![ActionResult::Assert(Outcome {
                result: ReportActionResultCodes::pass(),
                message: None,
            })]]),
            teardown: None,
        };

        assert_eq!(
            serde_json::to_value(report.into_resource().unwrap()).unwrap(),
            json!({
                "resourceType": "TestReport",
                "id": "t",
                "status": "completed",
                "testScript": "https://example.org/TestScript/t",
                "result": "pass",
                "test": [{ "action": [{ "assert": { "result": "pass" } }] }]
            })
        );
    }

    /// R5's `TestScript.url` is optional and `TestReport.testScript` is not:
    /// a script without a `url` is named by id, as R4's report names it.
    #[test]
    fn a_report_names_a_script_without_url_by_id() {
        let report = TestReport {
            id: Some("t".to_string()),
            extension: Vec::new(),
            result: ReportResultCodes::pass(),
            release: FHIRRelease::R5,
            script_id: Some("t".to_string()),
            script_url: None,
            setup: None,
            test: None,
            teardown: None,
        };

        let resource = serde_json::to_value(report.into_resource().unwrap()).unwrap();
        assert_eq!(resource["testScript"], json!("TestScript/t"));
    }
}
