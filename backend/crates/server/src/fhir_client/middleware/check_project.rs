use crate::fhir_client::{
    ClientState, ServerCTX,
    middleware::{Backend, Middleware, Next, Output},
    utilities::request_to_resource_type,
};
use haste_fhir_client::{
    request::{FHIRRequest, FHIRSearchTypeRequest, SearchRequest},
    url::{ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{AnyResourceType, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, SupportedFHIRVersions};
use std::sync::Arc;
use tracing::instrument;

/// Refuses every request made outside `project_id`.
pub struct CheckProject {
    project_id: ProjectId,
}

impl CheckProject {
    pub fn new(project_id: ProjectId) -> Self {
        Self { project_id }
    }
}

impl<B: Backend> Middleware<B> for CheckProject {
    #[instrument(
        name = "Check Project Middleware",
        skip(self, state, ctx, request, next)
    )]
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        if ctx.project == self.project_id {
            next.run(state, ctx, request)
        } else {
            Box::pin(std::future::ready(Err(OperationOutcomeError::fatal(
                IssueType::security(),
                format!(
                    "Must be in project {} to access this resource, not {}",
                    self.project_id, ctx.project,
                ),
            ))))
        }
    }
}

/// Reads of `resource_types` run in `project_id`, as its `fhir_version`,
/// whichever project the caller is in; writes, and reads of any other type,
/// stay where they are.
///
/// A search moved from another project returns its matches alone: its
/// `_include` and `_revinclude` would be resolved in `project_id` as well,
/// where they reach types other than `resource_types`. For the same reason
/// it takes no chained parameter and no `_list`.
pub struct MoveReadsToProject {
    project_id: ProjectId,
    fhir_version: SupportedFHIRVersions,
    resource_types: Vec<AnyResourceType>,
}

impl MoveReadsToProject {
    pub fn new(
        project_id: ProjectId,
        fhir_version: SupportedFHIRVersions,
        resource_types: Vec<AnyResourceType>,
    ) -> Self {
        Self {
            project_id,
            fhir_version,
            resource_types,
        }
    }

    /// Whether `request` is a read this runs in `project_id`.
    fn moves(&self, request: &FHIRRequest) -> bool {
        matches!(
            request,
            FHIRRequest::Read(_) | FHIRRequest::VersionRead(_) | FHIRRequest::Search(_)
        ) && request_to_resource_type(request)
            .is_some_and(|resource_type| self.resource_types.contains(resource_type))
    }
}

/// `request` without its `_include` and `_revinclude` parameters, when it is
/// a search.
fn without_includes(request: FHIRRequest) -> FHIRRequest {
    match request {
        FHIRRequest::Search(SearchRequest::Type(search)) => {
            FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
                resource_type: search.resource_type,
                parameters: ParsedParameters::new(
                    search
                        .parameters
                        .owned_parameters()
                        .into_iter()
                        .filter(|parameter| !matches!(parameter.name(), "_include" | "_revinclude"))
                        .collect(),
                ),
            }))
        }
        request => request,
    }
}

/// The parameter of `request`, a search, that reads another resource than
/// the one searched: a chain, which reads what a match references, or
/// `_list`, which reads a List. A search moved to another project takes
/// none: the other resource would be that project's too, of a type the
/// caller's own project may not read there.
fn reads_another_resource(request: &FHIRRequest) -> Option<&str> {
    let FHIRRequest::Search(SearchRequest::Type(search)) = request else {
        return None;
    };

    search
        .parameters
        .parameters()
        .iter()
        .map(|parameter| match parameter {
            ParsedParameter::Result(parameter) | ParsedParameter::Resource(parameter) => parameter,
        })
        .find(|parameter| parameter.is_chained() || parameter.name == "_list")
        .map(|parameter| parameter.name.as_str())
}

impl<B: Backend> Middleware<B> for MoveReadsToProject {
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        if !self.moves(&request) {
            return next.run(state, ctx, request);
        }

        let request = if ctx.project == self.project_id {
            request
        } else {
            if let Some(name) = reads_another_resource(&request) {
                return Box::pin(std::future::ready(Err(OperationOutcomeError::error(
                    IssueType::invalid(),
                    format!(
                        "The parameter '{name}' reads another resource, which a search of \
                         this type takes only in the tenant's system project."
                    ),
                ))));
            }
            without_includes(request)
        };
        let ctx = Arc::new(ctx.moved_to(
            ctx.tenant.clone(),
            self.project_id.clone(),
            self.fhir_version.clone(),
        ));
        next.run(state, ctx, request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_client::request::{FHIRCreateRequest, FHIRReadRequest, FHIRVersionReadRequest};
    use haste_fhir_model::Resource;
    use haste_fhir_model::r4::generated::resources as r4;
    use haste_fhir_model::shared::generated::resources::User;
    use haste_jwt::VersionId;

    fn tenant_auth() -> MoveReadsToProject {
        MoveReadsToProject::new(
            ProjectId::System,
            SupportedFHIRVersions::SYSTEM_PROJECT,
            vec![AnyResourceType::User, AnyResourceType::Project],
        )
    }

    fn read(resource_type: AnyResourceType) -> FHIRRequest {
        FHIRRequest::Read(FHIRReadRequest {
            resource_type,
            id: "id".to_string(),
        })
    }

    fn search(resource_type: AnyResourceType, query: &str) -> FHIRRequest {
        FHIRRequest::Search(SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type,
            parameters: ParsedParameters::try_from(query).expect("query parses"),
        }))
    }

    #[test]
    fn reads_of_the_named_types_move() {
        let middleware = tenant_auth();

        assert!(middleware.moves(&read(AnyResourceType::User)));
        assert!(middleware.moves(&read(AnyResourceType::Project)));
        assert!(
            middleware.moves(&FHIRRequest::VersionRead(FHIRVersionReadRequest {
                resource_type: AnyResourceType::User,
                id: "id".to_string(),
                version_id: VersionId::new("1".to_string()),
            }))
        );
        assert!(middleware.moves(&search(AnyResourceType::User, "email=a@example.org")));
    }

    #[test]
    fn reads_of_other_types_and_writes_stay() {
        let middleware = tenant_auth();

        assert!(!middleware.moves(&read(AnyResourceType::IdentityProvider)));
        assert!(!middleware.moves(&search(AnyResourceType::IdentityProvider, "name=idp")));
        assert!(!middleware.moves(&FHIRRequest::Create(FHIRCreateRequest {
            resource_type: AnyResourceType::User,
            resource: Resource::R4(r4::Resource::User(User::default())),
        })));
    }

    #[test]
    fn a_parameter_that_reads_another_resource_is_found() {
        let found = |query| {
            reads_another_resource(&search(AnyResourceType::User, query)).map(str::to_owned)
        };

        assert_eq!(found("email=a@example.org&role=member&_count=5"), None);
        assert_eq!(
            found("email=a@example.org&identityProvider.name=sso"),
            Some("identityProvider".to_owned())
        );
        assert_eq!(
            found("_haste-health-author:ClientApplication.name=cli"),
            Some("_haste-health-author".to_owned())
        );
        assert_eq!(found("_list=staff"), Some("_list".to_owned()));
        assert_eq!(
            found("email=a@example.org&_list=staff,admins"),
            Some("_list".to_owned())
        );
        assert_eq!(reads_another_resource(&read(AnyResourceType::User)), None);
    }

    #[test]
    fn a_moved_search_keeps_every_parameter_but_its_includes() {
        let FHIRRequest::Search(SearchRequest::Type(moved)) = without_includes(search(
            AnyResourceType::User,
            "email=a@example.org&_include=User:identityProvider\
             &_revinclude=Membership:user&_include:iterate=*&_count=5",
        )) else {
            panic!("a search stays a search");
        };

        let names: Vec<&str> = moved
            .parameters
            .parameters()
            .iter()
            .map(|parameter| parameter.name())
            .collect();
        assert_eq!(moved.resource_type, AnyResourceType::User);
        assert_eq!(names, vec!["email", "_count"]);
    }
}
