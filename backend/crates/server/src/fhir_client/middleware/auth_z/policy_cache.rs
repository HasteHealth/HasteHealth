//! The access policies that apply to a principal, looked up when its requests
//! need them instead of fixed in its token.
//!
//! A token says who the caller is. Which policies apply is read here and kept
//! for [`AccessControlConfig::policy_cache_seconds`], so a policy edited or
//! deleted, or an assignment removed, applies to the principal's requests within
//! that time on every server, without a new token. Two caches keep it, both for
//! that time:
//!
//! - a principal to the policies its assignments name;
//! - a policy to its current version, or to there being none.
//!
//! The search index finds a principal's assignments, so a new assignment applies
//! once it is indexed. The rest is read from the repository, which the index can
//! lag: an assignment deleted or moved to another principal stops applying, and
//! an edited policy applies, without waiting for the index. The server reads
//! through its connection pool and never a transaction's, so nothing a
//! transaction rolls back is kept.
//!
//! [`AccessControlConfig::policy_cache_seconds`]: crate::config::AccessControlConfig::policy_cache_seconds

use haste_access_control::AssignedPolicies;
use haste_fhir_client::request::{FHIRSearchTypeRequest, SearchRequest};
use haste_fhir_model::r4::generated::{
    resources::{AccessPolicyV2, AccessPolicyV3, Resource, ResourceType},
    types::{Meta, Reference},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{MAX_COUNT, SearchEngine};
use haste_jwt::{AuthorKind, ProjectId, ResourceId, TenantId, VersionId, claims::UserTokenClaims};
use haste_repository::{Repository, types::SupportedFHIRVersions};
use moka::future::Cache;
use std::{
    collections::{HashMap, HashSet},
    future::Future,
    sync::Arc,
    time::Duration,
};

/// Most principals one server keeps.
const MAX_PRINCIPALS: u64 = 100_000;
/// Most policies one server keeps.
const MAX_POLICIES: u64 = 20_000;

/// A principal as its assignments' `link` names it, in a project.
type PrincipalKey = (TenantId, ProjectId, String);

/// An `AccessPolicyV2` or `AccessPolicyV3` in a project.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PolicyKey {
    tenant: TenantId,
    project: ProjectId,
    resource_type: ResourceType,
    id: String,
}

/// A policy's current version, or that it has none: deleted, or never created.
#[derive(Clone)]
enum CachedPolicy {
    V2(VersionId, Arc<AccessPolicyV2>),
    V3(VersionId, Arc<AccessPolicyV3>),
    Absent,
}

/// The policies that apply to a request's caller.
#[derive(Default)]
pub struct ResolvedPolicies {
    pub policies: AssignedPolicies,
    /// The version of each policy, to record what decided the request.
    pub version_ids: Vec<VersionId>,
}

impl FromIterator<CachedPolicy> for ResolvedPolicies {
    fn from_iter<I: IntoIterator<Item = CachedPolicy>>(policies: I) -> Self {
        let mut resolved = Self::default();
        for policy in policies {
            match policy {
                CachedPolicy::V2(version_id, policy) => {
                    resolved.version_ids.push(version_id);
                    resolved.policies.v2.push(policy);
                }
                CachedPolicy::V3(version_id, policy) => {
                    resolved.version_ids.push(version_id);
                    resolved.policies.v3.push(policy);
                }
                CachedPolicy::Absent => {}
            }
        }
        resolved
    }
}

/// What [`PolicyCache`] reads. The server's is [`Store`].
pub trait PolicySource: Send + Sync {
    /// What the search index finds naming `principal` in `link`: its
    /// `AccessPolicyV2Assignment`s and `AccessPolicyV3Assignment`s, and the
    /// `AccessPolicyV2`s that name it in the deprecated `target.link`.
    fn find_linked(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        principal: &str,
    ) -> impl Future<Output = Result<Vec<(ResourceType, String)>, OperationOutcomeError>> + Send;

    /// The current version of each of `keys` that exists and is not deleted.
    fn read_current(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        keys: &[(ResourceType, ResourceId)],
    ) -> impl Future<Output = Result<Vec<Resource>, OperationOutcomeError>> + Send;
}

/// The repository and the search engine.
pub struct Store<Repo, Search> {
    repo: Arc<Repo>,
    search: Arc<Search>,
}

impl<Repo, Search: SearchEngine> Store<Repo, Search> {
    /// The ids of the `resource_type` resources the index finds naming
    /// `principal` in `link`.
    async fn search_linked(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        resource_type: ResourceType,
        principal: &str,
    ) -> Result<Vec<(ResourceType, String)>, OperationOutcomeError> {
        let request = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type,
            parameters: vec![
                ("link".to_string(), vec![principal.to_string()]),
                ("_count".to_string(), vec![MAX_COUNT.to_string()]),
            ]
            .into(),
        });

        let result = self
            .search
            .search(&SupportedFHIRVersions::R4, tenant, project, &request, None)
            .await?;

        Ok(result
            .entries
            .into_iter()
            .map(|entry| (entry.resource_type, entry.id.as_ref().to_string()))
            .collect())
    }
}

impl<Repo: Repository + Send + Sync, Search: SearchEngine + Send + Sync> PolicySource
    for Store<Repo, Search>
{
    async fn find_linked(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        principal: &str,
    ) -> Result<Vec<(ResourceType, String)>, OperationOutcomeError> {
        let (v2_assignments, v3_assignments, v2_policies) = tokio::try_join!(
            self.search_linked(
                tenant,
                project,
                ResourceType::AccessPolicyV2Assignment,
                principal
            ),
            self.search_linked(
                tenant,
                project,
                ResourceType::AccessPolicyV3Assignment,
                principal
            ),
            self.search_linked(tenant, project, ResourceType::AccessPolicyV2, principal),
        )?;

        Ok(v2_assignments
            .into_iter()
            .chain(v3_assignments)
            .chain(v2_policies)
            .collect())
    }

    async fn read_current(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        keys: &[(ResourceType, ResourceId)],
    ) -> Result<Vec<Resource>, OperationOutcomeError> {
        self.repo.read_latest_many(tenant, project, keys).await
    }
}

/// Which access policies apply to a principal, and each policy's current
/// version, kept for a configured time. See the module documentation.
pub struct PolicyCache<Source> {
    source: Source,
    /// `None` when the configured time is zero: every request reads.
    caches: Option<Caches>,
}

struct Caches {
    principals: Cache<PrincipalKey, Arc<[PolicyKey]>>,
    policies: Cache<PolicyKey, CachedPolicy>,
}

/// Which access policies apply to a caller, read from the repository and the
/// search engine and kept for a configured time.
pub type ServerPolicyCache<Repo, Search> = PolicyCache<Store<Repo, Search>>;

impl<Repo: Repository + Send + Sync, Search: SearchEngine + Send + Sync>
    PolicyCache<Store<Repo, Search>>
{
    /// Reads through `repo`, which must be the server's connection pool and not
    /// a transaction, and keeps what it reads for `lifetime`.
    pub fn new(repo: Arc<Repo>, search: Arc<Search>, lifetime: Duration) -> Self {
        Self::with_source(Store { repo, search }, lifetime)
    }
}

impl<Source: PolicySource> PolicyCache<Source> {
    pub fn with_source(source: Source, lifetime: Duration) -> Self {
        let caches = (!lifetime.is_zero()).then(|| Caches {
            principals: Cache::builder()
                .max_capacity(MAX_PRINCIPALS)
                .time_to_live(lifetime)
                .build(),
            policies: Cache::builder()
                .max_capacity(MAX_POLICIES)
                .time_to_live(lifetime)
                .build(),
        });

        PolicyCache { source, caches }
    }

    /// The policies that apply to the caller `claims` describe, in `tenant`
    /// and `project`. None for a caller no assignment can name.
    pub async fn resolve(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        claims: &UserTokenClaims,
    ) -> Result<ResolvedPolicies, OperationOutcomeError> {
        let Some(principal) = principal(claims) else {
            return Ok(ResolvedPolicies::default());
        };

        let keys = self.assigned(tenant, project, principal).await?;
        let policies = self.current(&keys).await?;

        Ok(policies.into_iter().collect())
    }

    /// The policies `principal`'s assignments name.
    async fn assigned(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        principal: String,
    ) -> Result<Arc<[PolicyKey]>, OperationOutcomeError> {
        let lookup = assigned_policies(&self.source, tenant, project, &principal);
        match &self.caches {
            None => lookup.await,
            // Concurrent misses for one principal share one lookup; a failed
            // lookup is not kept.
            Some(caches) => caches
                .principals
                .try_get_with((tenant.clone(), project.clone(), principal.clone()), lookup)
                .await
                .map_err(|error| OperationOutcomeError::new(None, error.outcome().clone())),
        }
    }

    /// The current version of each of `keys`, those not kept read in one go.
    async fn current(
        &self,
        keys: &[PolicyKey],
    ) -> Result<Vec<CachedPolicy>, OperationOutcomeError> {
        let mut found = Vec::with_capacity(keys.len());
        let mut missing = Vec::new();
        for key in keys {
            let cached = match &self.caches {
                Some(caches) => caches.policies.get(key).await,
                None => None,
            };
            match cached {
                Some(policy) => found.push(policy),
                None => missing.push(key),
            }
        }

        let Some(first) = missing.first() else {
            return Ok(found);
        };

        // A principal's policies are all in its own project.
        let read_keys = missing
            .iter()
            .map(|key| (key.resource_type, ResourceId::new(key.id.clone())))
            .collect::<Vec<_>>();
        let mut read = self
            .source
            .read_current(&first.tenant, &first.project, &read_keys)
            .await?
            .into_iter()
            .filter_map(cached_policy)
            .collect::<HashMap<_, _>>();

        for key in missing {
            let policy = read
                .remove(&(key.resource_type, key.id.clone()))
                .unwrap_or(CachedPolicy::Absent);
            if let Some(caches) = &self.caches {
                caches.policies.insert(key.clone(), policy.clone()).await;
            }
            found.push(policy);
        }

        Ok(found)
    }
}

/// The principal a token was issued for, as assignments name it: the
/// `Membership` of a user signed in to a project, or the `ClientApplication` of
/// a client credentials grant.
fn principal(claims: &UserTokenClaims) -> Option<String> {
    match (&claims.membership, &claims.resource_type) {
        (Some(membership), _) => Some(format!("Membership/{membership}")),
        (None, AuthorKind::ClientApplication) => {
            Some(format!("ClientApplication/{}", claims.user_id.as_ref()))
        }
        _ => None,
    }
}

/// The policies `principal`'s assignments name, as they are stored now.
async fn assigned_policies<Source: PolicySource>(
    source: &Source,
    tenant: &TenantId,
    project: &ProjectId,
    principal: &str,
) -> Result<Arc<[PolicyKey]>, OperationOutcomeError> {
    let policy_key = |resource_type: ResourceType, id: &str| PolicyKey {
        tenant: tenant.clone(),
        project: project.clone(),
        resource_type,
        id: id.to_string(),
    };

    let mut assignments = Vec::new();
    let mut policies = Vec::new();
    for (resource_type, id) in source.find_linked(tenant, project, principal).await? {
        match resource_type {
            ResourceType::AccessPolicyV2Assignment | ResourceType::AccessPolicyV3Assignment => {
                assignments.push((resource_type, ResourceId::new(id)));
            }
            // The deprecated `AccessPolicyV2.target.link`, as the index has it.
            ResourceType::AccessPolicyV2 => policies.push(policy_key(resource_type, &id)),
            _ => {}
        }
    }

    // The index can lag behind writes, so the stored assignment decides
    // whether it still links the principal, and to which policy.
    let stored = if assignments.is_empty() {
        Vec::new()
    } else {
        source.read_current(tenant, project, &assignments).await?
    };
    for assignment in stored {
        let (link, access_policy, policy_type) = match &assignment {
            Resource::AccessPolicyV2Assignment(assignment) => (
                &assignment.link,
                &assignment.accessPolicy,
                ResourceType::AccessPolicyV2,
            ),
            Resource::AccessPolicyV3Assignment(assignment) => (
                &assignment.link,
                &assignment.accessPolicy,
                ResourceType::AccessPolicyV3,
            ),
            _ => continue,
        };
        if reference(link) != Some(principal) {
            continue;
        }
        let policy_id = reference(access_policy)
            .and_then(|reference| reference.strip_prefix(policy_type.as_ref()))
            .and_then(|reference| reference.strip_prefix('/'));
        if let Some(id) = policy_id {
            policies.push(policy_key(policy_type, id));
        }
    }

    let mut seen = HashSet::new();
    policies.retain(|key| seen.insert(key.clone()));

    Ok(policies.into())
}

/// `Type/id` of a reference, as the search index matches it.
fn reference(reference: &Reference) -> Option<&str> {
    reference
        .reference
        .as_ref()
        .and_then(|reference| reference.value.as_deref())
}

/// A stored policy, keyed by type and id.
fn cached_policy(resource: Resource) -> Option<((ResourceType, String), CachedPolicy)> {
    match resource {
        Resource::AccessPolicyV2(policy) => {
            let id = policy.id.clone()?;
            let version_id = version_id(policy.meta.as_deref());
            Some((
                (ResourceType::AccessPolicyV2, id),
                CachedPolicy::V2(version_id, Arc::new(policy)),
            ))
        }
        Resource::AccessPolicyV3(policy) => {
            let id = policy.id.clone()?;
            let version_id = version_id(policy.meta.as_deref());
            Some((
                (ResourceType::AccessPolicyV3, id),
                CachedPolicy::V3(version_id, Arc::new(policy)),
            ))
        }
        _ => None,
    }
}

/// A stored resource's version. Every stored resource has one; a policy
/// without one still applies.
fn version_id(meta: Option<&Meta>) -> VersionId {
    VersionId::new(
        meta.and_then(|meta| meta.versionId.as_deref())
            .and_then(|version_id| version_id.value.clone())
            .unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::r4::generated::{
        resources::{AccessPolicyV2Assignment, AccessPolicyV3Assignment},
        terminology::IssueType,
        types::{FHIRId, FHIRString},
    };
    use haste_jwt::{AuthorId, UserRole, claims::SubscriptionTier, scopes::Scopes};
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    const ALICE: &str = "Membership/alice";

    /// The index and the repository, apart, so a test can let one lag the other.
    #[derive(Default)]
    struct FakeSource {
        /// What the index finds, by principal.
        linked: Mutex<HashMap<String, Vec<(ResourceType, String)>>>,
        /// What is stored now, by type and id.
        stored: Mutex<HashMap<(ResourceType, String), Resource>>,
        /// Index lookups that fail before one succeeds.
        failures: AtomicUsize,
        finds: AtomicUsize,
        reads: AtomicUsize,
    }

    impl FakeSource {
        fn index(&self, principal: &str, resource_type: ResourceType, id: &str) {
            self.linked
                .lock()
                .unwrap()
                .entry(principal.to_string())
                .or_default()
                .push((resource_type, id.to_string()));
        }

        fn store(&self, resource: Resource) {
            let key = (resource.resource_type(), resource.id().clone().unwrap());
            self.stored.lock().unwrap().insert(key, resource);
        }

        fn delete(&self, resource_type: ResourceType, id: &str) {
            self.stored
                .lock()
                .unwrap()
                .remove(&(resource_type, id.to_string()));
        }

        fn finds(&self) -> usize {
            self.finds.load(Ordering::SeqCst)
        }

        fn reads(&self) -> usize {
            self.reads.load(Ordering::SeqCst)
        }
    }

    impl PolicySource for FakeSource {
        async fn find_linked(
            &self,
            _tenant: &TenantId,
            _project: &ProjectId,
            principal: &str,
        ) -> Result<Vec<(ResourceType, String)>, OperationOutcomeError> {
            self.finds.fetch_add(1, Ordering::SeqCst);
            // Lets a concurrent request reach the cache while this lookup runs.
            tokio::task::yield_now().await;
            if self
                .failures
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok()
            {
                return Err(OperationOutcomeError::error(
                    IssueType::exception(),
                    "The index is unavailable.".to_string(),
                ));
            }
            Ok(self
                .linked
                .lock()
                .unwrap()
                .get(principal)
                .cloned()
                .unwrap_or_default())
        }

        fn read_current(
            &self,
            _tenant: &TenantId,
            _project: &ProjectId,
            keys: &[(ResourceType, ResourceId)],
        ) -> impl Future<Output = Result<Vec<Resource>, OperationOutcomeError>> + Send {
            self.reads.fetch_add(1, Ordering::SeqCst);
            let stored = self.stored.lock().unwrap();
            std::future::ready(Ok(keys
                .iter()
                .filter_map(|(resource_type, id)| {
                    stored
                        .get(&(*resource_type, id.as_ref().to_string()))
                        .cloned()
                })
                .collect()))
        }
    }

    fn tenant() -> TenantId {
        TenantId::new("tenant".to_string()).unwrap()
    }

    fn project(id: &str) -> ProjectId {
        ProjectId::new(id.to_string()).unwrap()
    }

    fn meta(version_id: &str) -> Meta {
        Meta {
            versionId: Some(Box::new(FHIRId::from(version_id.to_string()))),
            ..Default::default()
        }
    }

    fn to(reference: &str) -> Reference {
        Reference {
            reference: Some(Box::new(FHIRString::from(reference.to_string()))),
            ..Default::default()
        }
    }

    fn v2_policy(id: &str, version_id: &str) -> Resource {
        Resource::AccessPolicyV2(AccessPolicyV2 {
            id: Some(id.to_string()),
            meta: Some(Box::new(meta(version_id))),
            ..Default::default()
        })
    }

    fn v3_policy(id: &str, version_id: &str) -> Resource {
        Resource::AccessPolicyV3(AccessPolicyV3 {
            id: Some(id.to_string()),
            meta: Some(Box::new(meta(version_id))),
            ..Default::default()
        })
    }

    fn v2_assignment(id: &str, policy: &str, link: &str) -> Resource {
        Resource::AccessPolicyV2Assignment(AccessPolicyV2Assignment {
            id: Some(id.to_string()),
            meta: Some(Box::new(meta("1"))),
            accessPolicy: Box::new(to(&format!("AccessPolicyV2/{policy}"))),
            link: Box::new(to(link)),
        })
    }

    fn v3_assignment(id: &str, policy: &str, link: &str) -> Resource {
        Resource::AccessPolicyV3Assignment(AccessPolicyV3Assignment {
            id: Some(id.to_string()),
            meta: Some(Box::new(meta("1"))),
            accessPolicy: Box::new(to(&format!("AccessPolicyV3/{policy}"))),
            link: Box::new(to(link)),
            priority: None,
        })
    }

    fn claims(membership: Option<&str>, kind: AuthorKind, user_id: &str) -> UserTokenClaims {
        UserTokenClaims {
            sub: AuthorId::new(user_id.to_string()),
            exp: 0,
            aud: kind.as_ref().to_string(),
            user_role: UserRole::Member,
            project: Some(project("project")),
            tenant: tenant(),
            subscription_tier: SubscriptionTier::Free,
            scope: Scopes(vec![]),
            fhir_user: None,
            patient: None,
            encounter: None,
            client_id: None,
            user_id: AuthorId::new(user_id.to_string()),
            resource_type: kind,
            access_policy_version_ids: vec![],
            membership: membership.map(ToString::to_string),
            fhir_version: SupportedFHIRVersions::R4,
        }
    }

    fn alice() -> UserTokenClaims {
        claims(Some("alice"), AuthorKind::Membership, "alice-user")
    }

    /// Alice is assigned `AccessPolicyV3/p` (version `1`).
    fn assigned_to_alice() -> FakeSource {
        let source = FakeSource::default();
        source.index(ALICE, ResourceType::AccessPolicyV3Assignment, "a");
        source.store(v3_assignment("a", "p", ALICE));
        source.store(v3_policy("p", "1"));
        source
    }

    async fn resolve(cache: &PolicyCache<FakeSource>, claims: &UserTokenClaims) -> Vec<String> {
        resolve_in(cache, "project", claims).await
    }

    /// The version ids of the policies that apply, sorted.
    async fn resolve_in(
        cache: &PolicyCache<FakeSource>,
        project_id: &str,
        claims: &UserTokenClaims,
    ) -> Vec<String> {
        let resolved = cache
            .resolve(&tenant(), &project(project_id), claims)
            .await
            .unwrap();
        assert_eq!(
            resolved.version_ids.len(),
            resolved.policies.v2.len() + resolved.policies.v3.len()
        );
        let mut version_ids = resolved
            .version_ids
            .iter()
            .map(|version_id| version_id.as_ref().to_string())
            .collect::<Vec<_>>();
        version_ids.sort();
        version_ids
    }

    const LIFETIME: Duration = Duration::from_secs(60);

    #[tokio::test]
    async fn resolves_v2_v3_and_deprecated_target_link_policies() {
        let source = FakeSource::default();
        source.index(ALICE, ResourceType::AccessPolicyV2Assignment, "a2");
        source.index(ALICE, ResourceType::AccessPolicyV3Assignment, "a3");
        source.index(ALICE, ResourceType::AccessPolicyV2, "legacy");
        source.store(v2_assignment("a2", "p2", ALICE));
        source.store(v3_assignment("a3", "p3", ALICE));
        source.store(v2_policy("p2", "2"));
        source.store(v3_policy("p3", "3"));
        source.store(v2_policy("legacy", "7"));
        let cache = PolicyCache::with_source(source, LIFETIME);

        let resolved = cache
            .resolve(&tenant(), &project("project"), &alice())
            .await
            .unwrap();

        assert_eq!(resolved.policies.v2.len(), 2);
        assert_eq!(resolved.policies.v3.len(), 1);
        assert_eq!(resolve(&cache, &alice()).await, ["2", "3", "7"]);
    }

    #[tokio::test]
    async fn a_deleted_assignment_stops_applying_while_the_index_still_lists_it() {
        let source = assigned_to_alice();
        source.delete(ResourceType::AccessPolicyV3Assignment, "a");
        let cache = PolicyCache::with_source(source, LIFETIME);

        assert!(resolve(&cache, &alice()).await.is_empty());
    }

    #[tokio::test]
    async fn an_assignment_moved_to_another_principal_stops_applying() {
        let source = assigned_to_alice();
        source.store(v3_assignment("a", "p", "Membership/bob"));
        let cache = PolicyCache::with_source(source, LIFETIME);

        assert!(resolve(&cache, &alice()).await.is_empty());
    }

    #[tokio::test]
    async fn an_assignment_follows_its_current_policy() {
        let source = assigned_to_alice();
        source.store(v3_policy("other", "9"));
        source.store(v3_assignment("a", "other", ALICE));
        let cache = PolicyCache::with_source(source, LIFETIME);

        assert_eq!(resolve(&cache, &alice()).await, ["9"]);
    }

    #[tokio::test]
    async fn changes_apply_once_the_lifetime_passes() {
        let lifetime = Duration::from_millis(200);
        let cache = PolicyCache::with_source(assigned_to_alice(), lifetime);
        assert_eq!(resolve(&cache, &alice()).await, ["1"]);

        // Edited: the kept version holds until the lifetime passes.
        cache.source.store(v3_policy("p", "2"));
        assert_eq!(resolve(&cache, &alice()).await, ["1"]);
        assert_eq!(cache.source.finds(), 1);

        tokio::time::sleep(lifetime + Duration::from_millis(100)).await;
        assert_eq!(resolve(&cache, &alice()).await, ["2"]);

        // Unassigned: the same, while the index still lists the assignment.
        cache
            .source
            .delete(ResourceType::AccessPolicyV3Assignment, "a");
        assert_eq!(resolve(&cache, &alice()).await, ["2"]);

        tokio::time::sleep(lifetime + Duration::from_millis(100)).await;
        assert!(resolve(&cache, &alice()).await.is_empty());
    }

    #[tokio::test]
    async fn a_zero_lifetime_looks_up_every_request() {
        let cache = PolicyCache::with_source(assigned_to_alice(), Duration::ZERO);
        assert_eq!(resolve(&cache, &alice()).await, ["1"]);

        cache.source.store(v3_policy("p", "2"));
        assert_eq!(resolve(&cache, &alice()).await, ["2"]);
        assert_eq!(cache.source.finds(), 2);
    }

    #[tokio::test]
    async fn a_policy_that_does_not_exist_is_kept_as_such() {
        let source = assigned_to_alice();
        source.delete(ResourceType::AccessPolicyV3, "p");
        let cache = PolicyCache::with_source(source, LIFETIME);

        assert!(resolve(&cache, &alice()).await.is_empty());
        assert!(resolve(&cache, &alice()).await.is_empty());
        // The assignment and the policy, read once.
        assert_eq!(cache.source.reads(), 2);
    }

    #[tokio::test]
    async fn a_policy_is_read_once_for_every_principal_assigned_it() {
        let source = assigned_to_alice();
        source.index(
            "Membership/bob",
            ResourceType::AccessPolicyV3Assignment,
            "b",
        );
        source.store(v3_assignment("b", "p", "Membership/bob"));
        let cache = PolicyCache::with_source(source, LIFETIME);
        let bob = claims(Some("bob"), AuthorKind::Membership, "bob-user");

        assert_eq!(resolve(&cache, &alice()).await, ["1"]);
        assert_eq!(resolve(&cache, &bob).await, ["1"]);
        // Each principal's assignment, and the policy once.
        assert_eq!(cache.source.reads(), 3);
    }

    #[tokio::test]
    async fn concurrent_requests_share_one_lookup() {
        let cache = PolicyCache::with_source(assigned_to_alice(), LIFETIME);
        let claims = alice();

        let (first, second) = tokio::join!(resolve(&cache, &claims), resolve(&cache, &claims));

        assert_eq!(first, ["1"]);
        assert_eq!(second, ["1"]);
        assert_eq!(cache.source.finds(), 1);
    }

    #[tokio::test]
    async fn a_failed_lookup_is_not_kept() {
        let source = assigned_to_alice();
        source.failures.store(1, Ordering::SeqCst);
        let cache = PolicyCache::with_source(source, LIFETIME);

        assert!(
            cache
                .resolve(&tenant(), &project("project"), &alice())
                .await
                .is_err()
        );
        assert_eq!(resolve(&cache, &alice()).await, ["1"]);
    }

    #[tokio::test]
    async fn principals_are_kept_per_project() {
        let cache = PolicyCache::with_source(assigned_to_alice(), LIFETIME);

        resolve_in(&cache, "project", &alice()).await;
        resolve_in(&cache, "other-project", &alice()).await;

        assert_eq!(cache.source.finds(), 2);
    }

    #[tokio::test]
    async fn the_principal_is_the_membership_or_the_client() {
        assert_eq!(principal(&alice()).as_deref(), Some(ALICE));
        assert_eq!(
            principal(&claims(None, AuthorKind::ClientApplication, "agent")).as_deref(),
            Some("ClientApplication/agent")
        );

        let no_membership = claims(None, AuthorKind::Membership, "alice-user");
        assert_eq!(principal(&no_membership), None);
        let cache = PolicyCache::with_source(assigned_to_alice(), LIFETIME);
        assert!(resolve(&cache, &no_membership).await.is_empty());
        assert_eq!(cache.source.finds(), 0);
    }

    /// The cost of resolving a principal's policies once kept, which #1168
    /// puts under 20 µs at p99. Run with `--ignored --nocapture`.
    #[tokio::test]
    #[ignore = "a measurement, not a check"]
    async fn kept_resolution_cost() {
        let source = FakeSource::default();
        for n in 0..5 {
            let (assignment, policy) = (format!("a{n}"), format!("p{n}"));
            source.index(ALICE, ResourceType::AccessPolicyV3Assignment, &assignment);
            source.store(v3_assignment(&assignment, &policy, ALICE));
            source.store(v3_policy(&policy, "1"));
        }
        let cache = PolicyCache::with_source(source, LIFETIME);
        let (tenant, project, claims) = (tenant(), project("project"), alice());
        cache.resolve(&tenant, &project, &claims).await.unwrap();

        let mut samples = Vec::with_capacity(100_000);
        for _ in 0..100_000 {
            let start = std::time::Instant::now();
            let resolved = cache.resolve(&tenant, &project, &claims).await.unwrap();
            samples.push(start.elapsed());
            assert_eq!(resolved.policies.v3.len(), 5);
        }
        samples.sort();
        // The sample at `per_mille` thousandths of the way up.
        let at = |per_mille: usize| samples[samples.len() * per_mille / 1000 - 1];
        println!(
            "kept resolution of 5 policies: p50 {:?}, p99 {:?}, p99.9 {:?}",
            at(500),
            at(990),
            at(999)
        );
    }
}
