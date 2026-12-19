//! Records an AuditEvent for every request. What happened is described once,
//! as an [`Audit`], and built into the AuditEvent of the project's release.

use crate::fhir_client::{
    ClientState, ServerCTX,
    middleware::{Backend, Middleware, Next, Output},
};
use haste_fhir_client::{
    FHIRClient,
    request::{
        DeleteRequest, DeleteResponse, FHIRRequest, FHIRResponse, HistoryRequest,
        InvocationRequest, InvokeResponse, SearchRequest, SearchResponse, UpdateRequest,
    },
};
use haste_fhir_model::{
    FHIRRelease, Resource,
    terminology::{AuditEventAction, BoundCode},
    types::{Coding, FHIRString, FHIRUri, Reference},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_repository::fhir::FHIRRepository;
use std::sync::Arc;
use tracing::instrument;

mod r4;
#[cfg(feature = "r5")]
mod r5;

/// A request, as its AuditEvent records it in every release.
struct Audit {
    action: BoundCode<AuditEventAction>,
    /// The `restful-interaction` code: `create`, `history-instance`.
    subtype: &'static str,
    subtype_display: &'static str,
    resource_type: Option<String>,
    resource_id: Option<String>,
    /// Named values recorded on the entity, in order.
    details: Vec<(&'static str, String)>,
    /// The author, as `Membership/<id>`.
    agent: String,
    agent_id: String,
    /// `<tenant>/<project>`.
    site: String,
    /// When the request arrived.
    recorded: chrono::DateTime<chrono::Utc>,
}

/// The kind of every event: DICOM's "Application Activity".
const ACTIVITY: (&str, &str, &str) = (
    "http://dicom.nema.org/resources/ontology/DCM",
    "110100",
    "Application Activity",
);

/// The source's observer: this server.
const OBSERVER: (&str, &str) = ("Device/haste-server", "haste-server");

fn coding(system: &str, code: Option<String>, display: &str) -> Coding {
    Coding {
        system: Some(Box::new(FHIRUri::from(system.to_string()))),
        code: code.map(|code| Box::new(code.into())),
        display: Some(Box::new(FHIRString::from(display.to_string()))),
        ..Default::default()
    }
}

fn reference(reference: String) -> Box<Reference> {
    Box::new(Reference {
        reference: Some(Box::new(FHIRString::from(reference))),
        ..Default::default()
    })
}

/// How the request ended.
struct Outcome {
    success: bool,
    response_type: String,
    failure_type: String,
    description: String,
}

fn response_kind(response: &FHIRResponse) -> String {
    match response {
        FHIRResponse::Create(_) => "create".to_string(),
        FHIRResponse::Read(_) => "read".to_string(),
        FHIRResponse::VersionRead(_) => "version-read".to_string(),
        FHIRResponse::Update(_) => "update".to_string(),
        FHIRResponse::Patch(_) => "patch".to_string(),
        FHIRResponse::Delete(delete) => match delete {
            DeleteResponse::Instance(_) => "delete-instance".to_string(),
            DeleteResponse::Type(_) => "delete-type".to_string(),
            DeleteResponse::System(_) => "delete-system".to_string(),
        },
        FHIRResponse::Capabilities(_) => "capabilities".to_string(),
        FHIRResponse::Search(search) => match search {
            SearchResponse::Type(_) => "search-type".to_string(),
            SearchResponse::System(_) => "search-system".to_string(),
        },
        FHIRResponse::History(_) => "history".to_string(),
        FHIRResponse::Invoke(invoke) => match invoke {
            InvokeResponse::Instance(_) => "invoke-instance".to_string(),
            InvokeResponse::Type(_) => "invoke-type".to_string(),
            InvokeResponse::System(_) => "invoke-system".to_string(),
        },
        FHIRResponse::Batch(_) => "batch".to_string(),
        FHIRResponse::Transaction(_) => "transaction".to_string(),
        FHIRResponse::Accepted(_) => "accepted".to_string(),
    }
}

fn failure_response_type(error: &OperationOutcomeError) -> String {
    error
        .outcome()
        .issue
        .first()
        .and_then(|issue| issue.code.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

impl Outcome {
    fn of(result: &Result<FHIRResponse, OperationOutcomeError>) -> Self {
        match result {
            Ok(response) => Outcome {
                success: true,
                response_type: response_kind(response),
                failure_type: "none".to_string(),
                description: "request completed successfully".to_string(),
            },
            Err(error) => Outcome {
                success: false,
                response_type: "failure".to_string(),
                failure_type: failure_response_type(error),
                description: error.to_string(),
            },
        }
    }
}

impl Audit {
    /// The audit of a request in `ctx`, or `None` when the request has no
    /// tracing id to tie it to.
    fn new<Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError>>(
        ctx: &ServerCTX<Client>,
        action: BoundCode<AuditEventAction>,
        subtype: &'static str,
        subtype_display: &'static str,
        resource_type: Option<String>,
        resource_id: Option<String>,
        mut details: Vec<(&'static str, String)>,
    ) -> Option<Audit> {
        let tracing_id = ctx.tracing_id.as_ref()?;
        details.push(("tracing_id", tracing_id.clone()));
        details.push(("tenant", ctx.tenant.as_ref().to_string()));
        details.push(("project", ctx.project.as_ref().to_string()));
        details.push((
            "user_role",
            format!("{:?}", ctx.user.claims.user_role).to_lowercase(),
        ));

        Some(Audit {
            action,
            subtype,
            subtype_display,
            resource_type,
            resource_id,
            details,
            agent: format!(
                "{}/{}",
                ctx.user.claims.resource_type.as_ref(),
                ctx.user.claims.user_id.as_ref()
            ),
            agent_id: ctx.user.claims.user_id.as_ref().to_string(),
            site: format!("{}/{}", ctx.tenant.as_ref(), ctx.project.as_ref()),
            recorded: chrono::Utc::now(),
        })
    }

    /// The audit of `request`.
    fn of<Client: FHIRClient<Arc<ServerCTX<Client>>, OperationOutcomeError>>(
        ctx: &ServerCTX<Client>,
        request: &FHIRRequest,
    ) -> Option<Audit> {
        match request {
            FHIRRequest::Create(request) => Audit::new(
                ctx,
                AuditEventAction::c(),
                "create",
                "create",
                Some(request.resource_type.as_ref().to_string()),
                request.resource.id().as_ref().map(|s| s.to_string()),
                vec![],
            ),
            FHIRRequest::Read(request) => Audit::new(
                ctx,
                AuditEventAction::r(),
                "read",
                "read",
                Some(request.resource_type.as_ref().to_string()),
                Some(request.id.clone()),
                vec![],
            ),
            FHIRRequest::VersionRead(request) => Audit::new(
                ctx,
                AuditEventAction::r(),
                "read",
                "versioned read",
                Some(request.resource_type.as_ref().to_string()),
                Some(request.id.clone()),
                vec![("version_id", request.version_id.as_ref().to_string())],
            ),
            FHIRRequest::Update(request) => match request {
                UpdateRequest::Instance(instance) => Audit::new(
                    ctx,
                    AuditEventAction::u(),
                    "update",
                    "update",
                    Some(instance.resource_type.as_ref().to_string()),
                    Some(instance.id.clone()),
                    vec![],
                ),
                UpdateRequest::Conditional(conditional) => Audit::new(
                    ctx,
                    AuditEventAction::u(),
                    "update",
                    "conditional update",
                    Some(conditional.resource_type.as_ref().to_string()),
                    conditional.resource.id().as_ref().map(|s| s.to_string()),
                    vec![("conditional", "true".to_string())],
                ),
            },
            FHIRRequest::Patch(request) => Audit::new(
                ctx,
                AuditEventAction::u(),
                "patch",
                "patch",
                Some(request.resource_type.as_ref().to_string()),
                Some(request.id.clone()),
                vec![],
            ),
            FHIRRequest::Delete(request) => match request {
                DeleteRequest::Instance(instance) => Audit::new(
                    ctx,
                    AuditEventAction::d(),
                    "delete",
                    "delete",
                    Some(instance.resource_type.as_ref().to_string()),
                    Some(instance.id.clone()),
                    vec![],
                ),
                DeleteRequest::Type(type_request) => Audit::new(
                    ctx,
                    AuditEventAction::d(),
                    "delete",
                    "type delete",
                    Some(type_request.resource_type.as_ref().to_string()),
                    None,
                    vec![],
                ),
                DeleteRequest::System(_) => Audit::new(
                    ctx,
                    AuditEventAction::d(),
                    "delete",
                    "system delete",
                    None,
                    None,
                    vec![("scope", "system".to_string())],
                ),
            },
            FHIRRequest::Capabilities => Audit::new(
                ctx,
                AuditEventAction::r(),
                "capabilities",
                "capability statement",
                None,
                None,
                vec![],
            ),
            FHIRRequest::Search(request) => match request {
                SearchRequest::Type(type_request) => Audit::new(
                    ctx,
                    AuditEventAction::r(),
                    "search",
                    "type search",
                    Some(type_request.resource_type.as_ref().to_string()),
                    None,
                    vec![],
                ),
                SearchRequest::System(_) => Audit::new(
                    ctx,
                    AuditEventAction::r(),
                    "search",
                    "system search",
                    None,
                    None,
                    vec![("scope", "system".to_string())],
                ),
            },
            FHIRRequest::History(request) => match request {
                HistoryRequest::Instance(instance) => Audit::new(
                    ctx,
                    AuditEventAction::r(),
                    "history-instance",
                    "instance history",
                    Some(instance.resource_type.as_ref().to_string()),
                    Some(instance.id.clone()),
                    vec![],
                ),
                HistoryRequest::Type(type_request) => Audit::new(
                    ctx,
                    AuditEventAction::r(),
                    "history-type",
                    "type history",
                    Some(type_request.resource_type.as_ref().to_string()),
                    None,
                    vec![],
                ),
                HistoryRequest::System(_) => Audit::new(
                    ctx,
                    AuditEventAction::r(),
                    "history-system",
                    "system history",
                    None,
                    None,
                    vec![("scope", "system".to_string())],
                ),
            },
            FHIRRequest::Invocation(request) => match request {
                InvocationRequest::Instance(instance) => Audit::new(
                    ctx,
                    AuditEventAction::e(),
                    "operation",
                    "instance operation",
                    Some(instance.resource_type.as_ref().to_string()),
                    Some(instance.id.clone()),
                    vec![("operation", instance.operation.name().to_string())],
                ),
                InvocationRequest::Type(type_request) => Audit::new(
                    ctx,
                    AuditEventAction::e(),
                    "operation",
                    "type operation",
                    Some(type_request.resource_type.as_ref().to_string()),
                    None,
                    vec![("operation", type_request.operation.name().to_string())],
                ),
                InvocationRequest::System(system_request) => Audit::new(
                    ctx,
                    AuditEventAction::e(),
                    "operation",
                    "system operation",
                    None,
                    None,
                    vec![
                        ("scope", "system".to_string()),
                        ("operation", system_request.operation.name().to_string()),
                    ],
                ),
            },
            FHIRRequest::Batch(_) => Audit::new(
                ctx,
                AuditEventAction::e(),
                "batch",
                "batch",
                Some("Bundle".to_string()),
                None,
                vec![],
            ),
            FHIRRequest::Transaction(_) => Audit::new(
                ctx,
                AuditEventAction::e(),
                "transaction",
                "transaction",
                Some("Bundle".to_string()),
                None,
                vec![],
            ),
            FHIRRequest::Compartment(request) => Audit::new(
                ctx,
                AuditEventAction::r(),
                "search",
                "compartment search",
                Some(request.resource_type.as_ref().to_string()),
                Some(request.id.clone()),
                vec![("scope", "compartment".to_string())],
            ),
        }
    }
}

/// Builds the AuditEvent of a release from an audit and how its request ended.
type Build = fn(Audit, Outcome) -> Resource;

/// How the AuditEvent of `release` is built, or `None` for a release this
/// build has no model of, which records none.
fn builder(release: FHIRRelease) -> Option<Build> {
    match release {
        FHIRRelease::R4 => Some(r4::audit_event),
        #[cfg(feature = "r5")]
        FHIRRelease::R5 => Some(r5::audit_event),
        #[cfg(not(feature = "r5"))]
        FHIRRelease::R5 => None,
    }
}

/// Records an AuditEvent for every request when the audit repository is
/// configured. Once the response is known the event is built and written in
/// the background, so neither slows the caller.
#[derive(Debug)]
pub struct Auditing;

impl<B: Backend> Middleware<B> for Auditing {
    #[instrument(name = "Auditing Middleware", skip(self, state, ctx, request, next))]
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        let Some(audit_repo) = state.audit_repo.clone() else {
            return next.run(state, ctx, request);
        };

        Box::pin(async move {
            // A release with no AuditEvent describes nothing.
            let Some((build, audit)) = builder(ctx.fhir_version.release())
                .and_then(|build| Some((build, Audit::of(&ctx, &request)?)))
            else {
                return next.run(state, ctx, request).await;
            };

            let tenant = ctx.tenant.clone();
            let project = ctx.project.clone();
            let user = ctx.user.claims.clone();
            let fhir_version = ctx.fhir_version.clone();

            let result = next.run(state, ctx, request).await;
            let outcome = Outcome::of(&result);

            tokio::spawn(async move {
                if let Err(error) = FHIRRepository::create(
                    audit_repo.as_ref(),
                    &tenant,
                    &project,
                    &user,
                    &fhir_version,
                    build(audit, outcome),
                )
                .await
                {
                    tracing::warn!("Failed to persist audit event: {error:?}");
                }
            });

            result
        })
    }
}
