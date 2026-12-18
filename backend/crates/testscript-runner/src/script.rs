//! A `TestScript` and a `TestReport` in no release's types: what the runner
//! reads of a script ([`TestScript`]) and what it found ([`TestReport`]). Each
//! release (`r4`, `r5`) converts its own to and from them, written once by
//! [`conversions!`], so the runner is written once.
//!
//! Only what the runner reads is kept. Codes bound to a value set every
//! release shares stay typed; any other code or primitive is its text, as
//! `operation.resource` is a `code` in R4 and a `uri` in R5.

use haste_fhir_model::{
    FHIRRelease, Resource,
    shared::generated::resources::{
        TestScriptFixture, TestScriptSetupActionOperationRequestHeader, TestScriptVariable,
    },
    terminology::{
        AssertDirectionCodes, AssertOperatorCodes, BoundCode, ReportActionResultCodes,
        ReportResultCodes, ValueSetDef,
    },
    types::{Extension, FHIRCode, FHIRId, FHIRMarkdown, FHIRString, FHIRUri},
};

/// What the runner reads of a `TestScript`. Read from a release's
/// `TestScript` with `TryFrom<Resource>`.
#[derive(Debug, Clone)]
pub struct TestScript {
    /// The release the script is of, as which its fixtures, resource types
    /// and the server's responses are read.
    pub release: FHIRRelease,
    pub id: Option<String>,
    pub name: Option<String>,
    pub url: Option<String>,
    pub(crate) contained: Vec<Resource>,
    pub(crate) fixture: Vec<TestScriptFixture>,
    pub(crate) variable: Vec<TestScriptVariable>,
    pub(crate) setup: Option<Vec<Action>>,
    /// Each test's actions.
    pub(crate) test: Option<Vec<Vec<Action>>>,
    /// The teardown's operations.
    pub(crate) teardown: Option<Vec<Operation>>,
}

/// An action of the setup or of a test: an operation or an assertion.
#[derive(Debug, Clone)]
pub(crate) struct Action {
    pub operation: Option<Operation>,
    pub assert: Option<Assert>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Operation {
    pub extension: Vec<Extension>,
    /// `type.code`: `read`, `search`, ... Each release has its own codes.
    pub type_: Option<String>,
    /// The resource type it acts on, by name.
    pub resource: Option<String>,
    pub label: Option<String>,
    pub method: Option<String>,
    pub params: Option<String>,
    pub request_header: Vec<TestScriptSetupActionOperationRequestHeader>,
    pub request_id: Option<String>,
    pub response_id: Option<String>,
    pub source_id: Option<String>,
    pub target_id: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Assert {
    pub label: Option<String>,
    pub description: Option<String>,
    pub direction: Option<BoundCode<AssertDirectionCodes>>,
    pub compare_to_source_id: Option<String>,
    pub compare_to_source_expression: Option<String>,
    pub content_type: Option<String>,
    pub expression: Option<String>,
    pub header_field: Option<String>,
    pub operator: Option<BoundCode<AssertOperatorCodes>>,
    /// The resource type asserted, by name.
    pub resource: Option<String>,
    /// A `response` code. Each release has its own codes.
    pub response: Option<String>,
    pub response_code: Option<String>,
    pub source_id: Option<String>,
    pub value: Option<String>,
}

/// What a run found, written as its script's release's `TestReport` by
/// [`TestReport::into_resource`].
#[derive(Debug)]
pub struct TestReport {
    pub id: Option<String>,
    pub extension: Vec<Extension>,
    pub result: BoundCode<ReportResultCodes>,
    pub(crate) release: FHIRRelease,
    /// The script run: R4's `TestReport` names it by id, R5's by `url`.
    pub(crate) script_id: Option<String>,
    #[cfg_attr(not(feature = "r5"), allow(dead_code))]
    pub(crate) script_url: Option<String>,
    pub(crate) setup: Option<Vec<ActionResult>>,
    /// Each test's actions.
    pub(crate) test: Option<Vec<Vec<ActionResult>>>,
    /// The teardown's operations.
    pub(crate) teardown: Option<Vec<Outcome>>,
}

#[derive(Debug)]
pub(crate) enum ActionResult {
    Operation(Outcome),
    Assert(Outcome),
}

/// What an operation or an assertion came to, and why when it did not pass.
#[derive(Debug)]
pub(crate) struct Outcome {
    pub result: BoundCode<ReportActionResultCodes>,
    pub message: Option<String>,
}

impl TryFrom<Resource> for TestScript {
    type Error = Resource;

    /// A release's `TestScript` as the runner's. Any other resource is handed
    /// back.
    fn try_from(resource: Resource) -> Result<Self, Resource> {
        match resource.release() {
            FHIRRelease::R4 => crate::r4::test_script(resource),
            #[cfg(feature = "r5")]
            FHIRRelease::R5 => crate::r5::test_script(resource),
            #[cfg(not(feature = "r5"))]
            FHIRRelease::R5 => Err(resource),
        }
    }
}

impl TestReport {
    /// The script as `TestScript/<id>`: how R4's report names it, and R5's
    /// when the script has no `url`.
    pub(crate) fn script_by_id(&self) -> String {
        format!(
            "TestScript/{}",
            self.script_id.as_deref().unwrap_or_default()
        )
    }

    /// The report as its script's release's `TestReport`. `None` if the
    /// release has no model.
    #[must_use]
    pub fn into_resource(self) -> Option<Resource> {
        match self.release {
            FHIRRelease::R4 => Some(crate::r4::test_report(self)),
            #[cfg(feature = "r5")]
            FHIRRelease::R5 => Some(crate::r5::test_report(self)),
            #[cfg(not(feature = "r5"))]
            FHIRRelease::R5 => None,
        }
    }
}

/// A primitive's or a code's value as text, whatever its type.
pub(crate) trait Text {
    fn text(self) -> Option<String>;
}

impl<T: Text> Text for Option<T> {
    fn text(self) -> Option<String> {
        self.and_then(Text::text)
    }
}

impl<T: Text> Text for Box<T> {
    fn text(self) -> Option<String> {
        (*self).text()
    }
}

impl<VS: ValueSetDef> Text for BoundCode<VS> {
    fn text(self) -> Option<String> {
        self.as_str().map(str::to_string)
    }
}

macro_rules! primitive_text {
    ($($primitive:ty),*) => {
        $(impl Text for $primitive {
            fn text(self) -> Option<String> {
                self.value
            }
        })*
    };
}

primitive_text!(FHIRString, FHIRId, FHIRUri, FHIRCode, FHIRMarkdown);

pub(crate) fn markdown(value: String) -> FHIRMarkdown {
    FHIRMarkdown {
        value: Some(value),
        ..Default::default()
    }
}

/// A release's `test_script` and `test_report`, written once: each release names
/// the elements alike. `$r` is the release's generated resources, `$release`
/// its `FHIRRelease` and `Resource` variant, and `$test_script` makes its
/// `TestReport.testScript` of the [`TestReport`].
macro_rules! conversions {
    ($r:ident, $release:ident, $test_script:expr) => {
        /// `resource` as the runner's [`TestScript`](crate::script::TestScript)
        /// if it is the release's, else handed back.
        // The error is the resource handed back, no larger than what `Ok` holds.
        #[allow(clippy::result_large_err)]
        pub(crate) fn test_script(
            resource: haste_fhir_model::Resource,
        ) -> Result<$crate::script::TestScript, haste_fhir_model::Resource> {
            use $crate::script::{Action, Assert, Operation, TestScript, Text};
            let haste_fhir_model::Resource::$release($r::Resource::TestScript(script)) = resource
            else {
                return Err(resource);
            };
            let operation = |operation: $r::TestScriptSetupActionOperation| Operation {
                extension: operation.extension.unwrap_or_default(),
                type_: operation.type_.and_then(|type_| type_.code).text(),
                resource: operation.resource.text(),
                label: operation.label.text(),
                method: operation.method.text(),
                params: operation.params.text(),
                request_header: operation.requestHeader.unwrap_or_default(),
                request_id: operation.requestId.text(),
                response_id: operation.responseId.text(),
                source_id: operation.sourceId.text(),
                target_id: operation.targetId.text(),
                url: operation.url.text(),
            };
            let assert = |assert: $r::TestScriptSetupActionAssert| Assert {
                label: assert.label.text(),
                description: assert.description.text(),
                direction: assert.direction,
                compare_to_source_id: assert.compareToSourceId.text(),
                compare_to_source_expression: assert.compareToSourceExpression.text(),
                content_type: assert.contentType.text(),
                expression: assert.expression.text(),
                header_field: assert.headerField.text(),
                operator: assert.operator,
                resource: assert.resource.text(),
                response: assert.response.text(),
                response_code: assert.responseCode.text(),
                source_id: assert.sourceId.text(),
                value: assert.value.text(),
            };

            Ok(TestScript {
                release: haste_fhir_model::FHIRRelease::$release,
                id: script.id,
                name: script.name.text(),
                url: script.url.text(),
                contained: script
                    .contained
                    .unwrap_or_default()
                    .into_iter()
                    .map(haste_fhir_model::Resource::$release)
                    .collect(),
                fixture: script.fixture.unwrap_or_default(),
                variable: script.variable.unwrap_or_default(),
                setup: script.setup.map(|setup| {
                    setup
                        .action
                        .into_iter()
                        .map(|action| Action {
                            operation: action.operation.map(operation),
                            assert: action.assert.map(assert),
                        })
                        .collect()
                }),
                test: script.test.map(|tests| {
                    tests
                        .into_iter()
                        .map(|test| {
                            test.action
                                .into_iter()
                                .map(|action| Action {
                                    operation: action.operation.map(operation),
                                    assert: action.assert.map(assert),
                                })
                                .collect()
                        })
                        .collect()
                }),
                teardown: script.teardown.map(|teardown| {
                    teardown
                        .action
                        .into_iter()
                        .map(|action| operation(action.operation))
                        .collect()
                }),
            })
        }

        /// `report` as the release's `TestReport`.
        pub(crate) fn test_report(
            report: $crate::script::TestReport,
        ) -> haste_fhir_model::Resource {
            use haste_fhir_model::{
                shared::generated::resources::{
                    TestReportSetupActionOperation, TestReportTeardown, TestReportTeardownAction,
                },
                terminology::ReportStatusCodes,
            };
            use $crate::script::{ActionResult, Outcome, markdown};
            let operation = |outcome: Outcome| TestReportSetupActionOperation {
                result: outcome.result,
                message: outcome.message.map(markdown).map(Box::new),
                ..Default::default()
            };
            let action = |result: ActionResult| match result {
                ActionResult::Operation(outcome) => (Some(operation(outcome)), None),
                ActionResult::Assert(outcome) => (
                    None,
                    Some($r::TestReportSetupActionAssert {
                        result: outcome.result,
                        message: outcome.message.map(markdown).map(Box::new),
                        ..Default::default()
                    }),
                ),
            };

            haste_fhir_model::Resource::$release($r::Resource::TestReport($r::TestReport {
                testScript: $test_script(&report),
                id: report.id,
                extension: (!report.extension.is_empty()).then_some(report.extension),
                status: ReportStatusCodes::completed(),
                result: report.result,
                setup: report.setup.map(|actions| $r::TestReportSetup {
                    action: actions
                        .into_iter()
                        .map(|result| {
                            let (operation, assert) = action(result);
                            $r::TestReportSetupAction {
                                operation,
                                assert,
                                ..Default::default()
                            }
                        })
                        .collect(),
                    ..Default::default()
                }),
                test: report.test.map(|tests| {
                    tests
                        .into_iter()
                        .map(|actions| $r::TestReportTest {
                            action: actions
                                .into_iter()
                                .map(|result| {
                                    let (operation, assert) = action(result);
                                    $r::TestReportTestAction {
                                        operation,
                                        assert,
                                        ..Default::default()
                                    }
                                })
                                .collect(),
                            ..Default::default()
                        })
                        .collect()
                }),
                teardown: report.teardown.map(|outcomes| TestReportTeardown {
                    action: outcomes
                        .into_iter()
                        .map(|outcome| TestReportTeardownAction {
                            operation: operation(outcome),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }),
                ..Default::default()
            }))
        }
    };
}

pub(crate) use conversions;
