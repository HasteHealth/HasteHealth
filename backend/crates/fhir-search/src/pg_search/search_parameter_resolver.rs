use std::sync::Arc;

use haste_fhir_client::request::SearchRequest;
use haste_fhir_model::FHIRRelease;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use sqlx::{Pool, Postgres};

use super::{schema_registry, search};
use crate::{
    SearchOptions, SearchReturn,
    memory::SystemParameters,
    project_parameters::{IndexSearch, ProjectParameterResolver},
};

/// Resolves the base parameters plus each project's own, found in the
/// Postgres search index.
pub type PgSearchParameterResolver<Repo> = ProjectParameterResolver<PgIndexSearch, Repo>;

/// The Postgres search index, searched with the base parameters.
#[derive(Clone)]
pub struct PgIndexSearch {
    pool: Pool<Postgres>,
}

impl PgIndexSearch {
    #[must_use]
    pub fn new(pool: Pool<Postgres>) -> Self {
        PgIndexSearch { pool }
    }
}

impl IndexSearch for PgIndexSearch {
    async fn search(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        request: &SearchRequest,
        options: &SearchOptions,
    ) -> Result<SearchReturn, OperationOutcomeError> {
        search::execute_search(
            &self.pool,
            Arc::new(SystemParameters),
            schema_registry(release),
            tenant,
            project,
            request,
            Some(options),
        )
        .await
    }
}
