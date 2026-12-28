//! Keeps the secrets of a `ClientApplication` and an `IdentityProvider` in
//! the server (see [`haste_repository::secret_elements`]).
//!
//! On the way out every resource is masked: a caller sees that a secret is
//! set, never the secret or what is stored for it. That holds for every kind
//! of response, so for the entries of a search, a history, a batch or a
//! transaction and for the output of an operation too. What needs the stored
//! secret (client authentication, federated login) reads the repository.
//!
//! On the way in a write is read against what the caller was shown:
//!
//! - a secret with a value is the new secret;
//! - the masked secret, sent back as it was read, keeps the secret the
//!   resource has now;
//! - no secret removes it.
//!
//! Only a live resource has a secret to keep. A create, and an update that
//! brings back a deleted id or makes a new one, starts without one whatever
//! it sends back, so a new client never takes up a secret an earlier client
//! of the same id had.
//!
//! A new secret leaves its resource, which keeps only the marker of when it
//! was set. A client's is hashed into `client_secret_hash`; an identity
//! provider's is encrypted under its tenant's key into `tenant_secret`. What
//! is stored for a secret is written, kept or deleted in the same transaction
//! as its resource, after storage, which is when a new resource has its id.
//! Deleting the resource deletes it. Even one left behind is never used: it
//! counts only for a resource whose marker names it (see
//! [`crate::auth_n::client_secret`] and [`crate::auth_n::provider_secret`]).
//!
//! A resource last written before its secret left it holds the secret itself
//! until it is written again.
//!
//! A patch is applied to the masked resource: it changes what the caller can
//! read, and cannot copy or test what they cannot.

use crate::{
    auth_n::client_secret,
    fhir_client::{
        ClientState, ServerCTX,
        middleware::{Backend, Middleware, Next, Output, storage::patch_resource},
    },
    services::TransactionError,
    tenant_secrets::TenantSecrets,
};
use haste_encryption::Secret;
use haste_fhir_client::request::{
    DeleteRequest, DeleteResponse, FHIRPatchResponse, FHIRRequest, FHIRResponse,
    FHIRUpdateInstanceRequest, HistoryResponse, InvokeResponse, SearchResponse, UpdateRequest,
};
use haste_fhir_model::{AnyResourceType, Resource, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::ResourceId;
use haste_repository::{
    client_secret_hash::ClientSecretHashProvider,
    fhir::FHIRRepository,
    secret_elements::{self, mask, mask_bundle},
    tenant_secret::{TenantSecretKind, TenantSecretProvider},
};
use std::sync::Arc;

pub struct SecretElements;

fn holds_secret(resource_type: AnyResourceType) -> bool {
    matches!(
        resource_type,
        AnyResourceType::ClientApplication | AnyResourceType::IdentityProvider
    )
}

/// What a write does to what is stored for its resource's secret, once
/// storage has written the resource.
enum SecretWrite {
    /// A client's new secret: its hash, under the time in the client's
    /// marker.
    PutHash { hash: String, set_at: i64 },
    /// An identity provider's new secret, encrypted once the provider has its
    /// id, under the time in the provider's marker.
    PutEncrypted { secret: Secret, set_at: i64 },
    /// The resource kept its secret, and what is stored for it stays.
    Keep,
    /// The resource has no secret: whatever is stored for its id goes.
    Delete,
}

/// Whether `written` sends its secret back as it was shown.
fn keeps_secret(written: &Resource) -> bool {
    secret_elements::secret(written).is_some_and(secret_elements::is_masked)
}

/// The live resource `id` names, secret included: `None` when it was deleted
/// or never written.
async fn live<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    resource_type: &AnyResourceType,
    id: &str,
) -> Result<Option<Resource>, OperationOutcomeError> {
    state
        .repo
        .read_latest(
            &ctx.tenant,
            &ctx.project,
            resource_type,
            &ResourceId::new(id.to_string()),
        )
        .await
}

/// The live resource an update by `id` replaces, when `written` keeps its
/// secret: nothing else needs it.
async fn replaced<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    written: &Resource,
    id: Option<&str>,
) -> Result<Option<Resource>, OperationOutcomeError> {
    if !keeps_secret(written) {
        return Ok(None);
    }

    // A conditional update finds its resource by search. Without an id there
    // is no telling here whose secret the write would keep.
    let Some(id) = id else {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "A masked secret is kept only in an update that names the resource by id. Send the secret, or the resource's id."
                .to_string(),
        ));
    };

    live(state, ctx, &written.resource_type(), id).await
}

/// Gives `written`, a client or an identity provider, its secret as it is
/// stored: the marker of the secret it sends, the marker it keeps from
/// `replaced` when it sends the masked secret back, or none. Says what that
/// does to what is stored for the secret.
async fn store_secret(
    written: &mut Resource,
    replaced: Option<&Resource>,
) -> Result<SecretWrite, OperationOutcomeError> {
    let is_client = written.resource_type() == AnyResourceType::ClientApplication;
    // An identity provider without `oidc` has nowhere to hold a secret.
    let Some(slot) = secret_elements::secret_mut(written) else {
        return Ok(SecretWrite::Delete);
    };

    // The secret the write sends, the one it keeps, or none.
    let secret = match slot.as_deref() {
        Some(element) if element.value.is_some() => element.value.clone(),
        Some(element) if secret_elements::is_masked(element) => {
            match replaced.and_then(secret_elements::secret) {
                // What is stored for it stays, and the marker that names it.
                Some(kept) if secret_elements::set_at(kept).is_some() => {
                    *slot = Some(Box::new(kept.clone()));
                    return Ok(SecretWrite::Keep);
                }
                // A secret still in its resource leaves it now.
                Some(kept) => kept.value.clone().filter(|secret| !secret.is_empty()),
                None => None,
            }
        }
        // No secret, or an element without one.
        _ => None,
    };

    let Some(secret) = secret else {
        *slot = None;
        return Ok(SecretWrite::Delete);
    };

    let set_at = client_secret::now();
    *slot = Some(Box::new(secret_elements::stored_secret(set_at)));
    Ok(if is_client {
        SecretWrite::PutHash {
            hash: client_secret::hash(secret).await?,
            set_at,
        }
    } else {
        SecretWrite::PutEncrypted {
            secret: Secret::new(secret.into_bytes()),
            set_at,
        }
    })
}

/// `request`, a write of a resource that holds a secret, made ready to store:
/// a patch is applied to what the caller was shown and becomes an update.
/// Returns it with what becomes of what is stored for its secret, and whether
/// it was a patch.
async fn prepare<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    request: FHIRRequest,
) -> Result<(FHIRRequest, Option<SecretWrite>, bool), OperationOutcomeError> {
    match request {
        FHIRRequest::Create(mut create) => {
            let write = store_secret(&mut create.resource, None).await?;
            Ok((FHIRRequest::Create(create), Some(write), false))
        }
        FHIRRequest::Update(UpdateRequest::Instance(mut update)) => {
            let replaced = replaced(state, ctx, &update.resource, Some(&update.id)).await?;
            let write = store_secret(&mut update.resource, replaced.as_ref()).await?;
            Ok((
                FHIRRequest::Update(UpdateRequest::Instance(update)),
                Some(write),
                false,
            ))
        }
        FHIRRequest::Update(UpdateRequest::Conditional(mut update)) => {
            let id = update.resource.id().clone();
            let replaced = replaced(state, ctx, &update.resource, id.as_deref()).await?;
            let write = store_secret(&mut update.resource, replaced.as_ref()).await?;
            Ok((
                FHIRRequest::Update(UpdateRequest::Conditional(update)),
                Some(write),
                false,
            ))
        }
        FHIRRequest::Patch(patch) => {
            let Some(stored) = live(state, ctx, &patch.resource_type, &patch.id).await? else {
                // Nothing to patch: storage says so.
                return Ok((FHIRRequest::Patch(patch), None, false));
            };
            let mut shown = stored.clone();
            mask(&mut shown);
            let mut resource = patch_resource(&shown, &patch, state.config.max_request_body_size)?;
            let write = store_secret(&mut resource, Some(&stored)).await?;
            Ok((
                FHIRRequest::Update(UpdateRequest::Instance(FHIRUpdateInstanceRequest {
                    resource_type: patch.resource_type,
                    id: patch.id,
                    resource,
                })),
                Some(write),
                true,
            ))
        }
        other => Ok((other, None, false)),
    }
}

/// The resource a write stored.
fn stored(response: &FHIRResponse) -> Option<&Resource> {
    match response {
        FHIRResponse::Create(create) => Some(&create.resource),
        FHIRResponse::Update(update) => Some(&update.resource),
        _ => None,
    }
}

/// Deletes what is stored for the secret of the `resource_type` that `id`
/// names. An identity provider is written only in the system project, so its
/// id names it in its tenant.
async fn delete_stored<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    resource_type: AnyResourceType,
    id: &str,
) -> Result<(), OperationOutcomeError> {
    match resource_type {
        AnyResourceType::ClientApplication => state
            .repo
            .delete_client_secret_hash(&ctx.tenant, &ctx.project, id)
            .await
            .map(|_| ()),
        AnyResourceType::IdentityProvider => state
            .repo
            .delete_tenant_secret(&ctx.tenant, TenantSecretKind::IdpClientSecret, id)
            .await
            .map(|_| ()),
        _ => Ok(()),
    }
}

/// Writes, keeps or deletes what is stored for the secret of the resource
/// `response` stored.
async fn write_stored<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    response: &FHIRResponse,
    write: SecretWrite,
) -> Result<(), OperationOutcomeError> {
    let resource = stored(response);
    let Some((resource, id)) = resource.zip(resource.and_then(|stored| stored.id().as_deref()))
    else {
        return Err(OperationOutcomeError::fatal(
            IssueType::exception(),
            "A resource that holds a secret was written without an id.".to_string(),
        ));
    };

    match write {
        SecretWrite::PutHash { hash, set_at } => {
            state
                .repo
                .put_client_secret_hash(
                    &ctx.tenant,
                    &ctx.project,
                    id,
                    &hash,
                    client_secret::offset_date_time(set_at),
                )
                .await
        }
        // Encrypted here and not before storage: the secret is bound to its
        // provider's id, which a create has only now.
        SecretWrite::PutEncrypted { secret, set_at } => {
            TenantSecrets::new(&state.tenant_keys, state.repo.as_ref())
                .put_set_at(
                    &ctx.tenant,
                    TenantSecretKind::IdpClientSecret,
                    id,
                    secret.expose_bytes(),
                    client_secret::offset_date_time(set_at),
                )
                .await
        }
        SecretWrite::Keep => Ok(()),
        SecretWrite::Delete => delete_stored(state, ctx, resource.resource_type(), id).await,
    }
}

/// Stores a write of a resource that holds a secret, and what is stored for
/// the secret with it.
async fn write<'a, B: Backend>(
    state: &'a ClientState<B>,
    ctx: Arc<ServerCTX<B>>,
    request: FHIRRequest,
    next: Next<'a, B>,
) -> Result<FHIRResponse, OperationOutcomeError> {
    // What a delete names: what is stored for its secret goes with it.
    let deleted = match &request {
        FHIRRequest::Delete(DeleteRequest::Instance(delete)) => {
            Some((delete.resource_type, delete.id.clone()))
        }
        _ => None,
    };

    let (request, secret_write, patched) = prepare(state, &ctx, request).await?;
    let response = next.run(state, ctx.clone(), request).await?;

    if let Some((resource_type, id)) = deleted {
        delete_stored(state, &ctx, resource_type, &id).await?;
    }
    if let Some(secret_write) = secret_write {
        write_stored(state, &ctx, &response, secret_write).await?;
    }

    Ok(match response {
        FHIRResponse::Update(update) if patched => FHIRResponse::Patch(FHIRPatchResponse {
            resource: update.resource,
        }),
        other => other,
    })
}

/// Whether `request` writes or deletes a resource that holds a secret, which
/// has to happen in one transaction with what is stored for the secret.
fn writes_secret(request: &FHIRRequest) -> bool {
    let resource_type = match request {
        FHIRRequest::Create(create) => create.resource_type,
        FHIRRequest::Update(UpdateRequest::Instance(update)) => update.resource_type,
        FHIRRequest::Update(UpdateRequest::Conditional(update)) => update.resource_type,
        FHIRRequest::Patch(patch) => patch.resource_type,
        FHIRRequest::Delete(DeleteRequest::Instance(delete)) => delete.resource_type,
        _ => return false,
    };
    holds_secret(resource_type)
}

/// [`write`] in a transaction of its own, unless the caller holds one.
async fn write_in_transaction<'a, B: Backend>(
    state: &'a ClientState<B>,
    ctx: Arc<ServerCTX<B>>,
    request: FHIRRequest,
    next: Next<'a, B>,
) -> Result<FHIRResponse, OperationOutcomeError> {
    if state.repo.in_transaction() {
        return write(state, ctx, request, next).await;
    }

    let repo = Arc::new(state.repo.transaction(true).await?);
    let result = {
        let transaction_state = state.with_repo(repo.clone());
        write(&transaction_state, ctx, request, next).await
    };

    let repo = Arc::try_unwrap(repo).map_err(|_| TransactionError::ClientStillShared)?;
    match result {
        Ok(response) => {
            repo.commit().await?;
            Ok(response)
        }
        Err(error) => {
            repo.rollback().await?;
            Err(error)
        }
    }
}

/// Masks every resource `response` carries. Each kind of response is named,
/// so a new one has to say here what it carries.
fn mask_response(response: &mut FHIRResponse) {
    match response {
        FHIRResponse::Create(create) => mask(&mut create.resource),
        FHIRResponse::Read(read) => {
            if let Some(resource) = &mut read.resource {
                mask(resource);
            }
        }
        FHIRResponse::VersionRead(vread) => mask(&mut vread.resource),
        FHIRResponse::Update(update) => mask(&mut update.resource),
        FHIRResponse::Patch(patch) => mask(&mut patch.resource),
        FHIRResponse::Delete(DeleteResponse::Instance(delete)) => mask(&mut delete.resource),
        FHIRResponse::Search(SearchResponse::Type(search)) => mask_bundle(&mut search.bundle),
        FHIRResponse::Search(SearchResponse::System(search)) => mask_bundle(&mut search.bundle),
        FHIRResponse::History(HistoryResponse::Instance(history)) => {
            mask_bundle(&mut history.bundle);
        }
        FHIRResponse::History(HistoryResponse::Type(history)) => mask_bundle(&mut history.bundle),
        FHIRResponse::History(HistoryResponse::System(history)) => {
            mask_bundle(&mut history.bundle);
        }
        FHIRResponse::Invoke(InvokeResponse::Instance(invoke)) => mask(&mut invoke.resource),
        FHIRResponse::Invoke(InvokeResponse::Type(invoke)) => mask(&mut invoke.resource),
        FHIRResponse::Invoke(InvokeResponse::System(invoke)) => mask(&mut invoke.resource),
        FHIRResponse::Batch(batch) => mask_bundle(&mut batch.resource),
        FHIRResponse::Transaction(transaction) => mask_bundle(&mut transaction.resource),
        FHIRResponse::Delete(DeleteResponse::Type(_) | DeleteResponse::System(_))
        | FHIRResponse::Capabilities(_)
        | FHIRResponse::Accepted(_) => {}
    }
}

impl<B: Backend> Middleware<B> for SecretElements {
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        Box::pin(async move {
            let mut response = if writes_secret(&request) {
                write_in_transaction(state, ctx, request, next).await?
            } else {
                next.run(state, ctx, request).await?
            };
            mask_response(&mut response);
            Ok(response)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::{FHIRRelease, Json};
    use serde_json::{Value, json};

    fn resource(json: Value) -> Resource {
        FHIRRelease::R4.parse_any_type_value(json).unwrap()
    }

    fn json_of(resource: &Resource) -> Value {
        resource.to_json_value().unwrap()
    }

    fn masked() -> Value {
        json!({"extension": [{"url": secret_elements::DATA_ABSENT_REASON, "valueCode": "masked"}]})
    }

    fn client(secret: Option<Value>, shown_secret: Option<Value>) -> Value {
        let mut client = json!({
            "resourceType": "ClientApplication",
            "id": "c1",
            "name": "A client",
            "grantType": ["client_credentials"],
            "responseTypes": "token",
        });
        if let Some(secret) = secret {
            client["secret"] = secret;
        }
        if let Some(shown) = shown_secret {
            client["_secret"] = shown;
        }
        client
    }

    fn provider(secret: Option<Value>, shown_secret: Option<Value>) -> Value {
        let mut provider = json!({
            "resourceType": "IdentityProvider",
            "id": "i1",
            "name": "A provider",
            "status": "active",
            "accessType": "oidc",
            "oidc": {
                "authorization_endpoint": "https://idp.example/authorize",
                "token_endpoint": "https://idp.example/token",
                "client": {"clientId": "haste"},
            },
        });
        if let Some(secret) = secret {
            provider["oidc"]["client"]["secret"] = secret;
        }
        if let Some(shown) = shown_secret {
            provider["oidc"]["client"]["_secret"] = shown;
        }
        provider
    }

    /// A client stored with a hashed secret set at `set_at`.
    fn hashed_client(set_at: i64) -> Resource {
        let mut stored = resource(client(None, None));
        *secret_elements::secret_mut(&mut stored).unwrap() =
            Some(Box::new(secret_elements::stored_secret(set_at)));
        stored
    }

    /// A provider stored with its secret in the secret store, set at `set_at`.
    fn stored_provider(set_at: i64) -> Resource {
        let mut stored = resource(provider(None, None));
        *secret_elements::secret_mut(&mut stored).unwrap() =
            Some(Box::new(secret_elements::stored_secret(set_at)));
        stored
    }

    /// What the caller is shown of `stored`'s secret, to send back.
    fn shown_secret(stored: &Resource) -> Value {
        let stored = json_of(stored);
        let element = stored
            .get("_secret")
            .unwrap_or_else(|| &stored["oidc"]["client"]["_secret"]);
        element.clone()
    }

    fn set_at_of(resource: &Resource) -> Option<i64> {
        secret_elements::secret(resource).and_then(secret_elements::set_at)
    }

    #[tokio::test]
    async fn a_new_client_secret_is_hashed_and_only_its_marker_stored() {
        let mut written = resource(client(Some(json!("s3cret")), None));
        let before = client_secret::now();

        let SecretWrite::PutHash { hash, set_at } = store_secret(&mut written, None).await.unwrap()
        else {
            panic!("no hash to put");
        };

        assert!(hash.starts_with("$argon2id$"), "{hash}");
        assert!(set_at >= before);
        assert_eq!(set_at_of(&written), Some(set_at));
        let stored = json_of(&written);
        assert!(stored.get("secret").is_none(), "{stored}");
        assert!(!stored.to_string().contains("s3cret"));
    }

    #[tokio::test]
    async fn a_new_identity_provider_secret_leaves_only_its_marker() {
        let mut written = resource(provider(Some(json!("idp-s3cret")), None));
        let before = client_secret::now();

        let SecretWrite::PutEncrypted { secret, set_at } =
            store_secret(&mut written, None).await.unwrap()
        else {
            panic!("no secret to encrypt");
        };

        assert_eq!(secret.expose_bytes(), b"idp-s3cret");
        assert!(set_at >= before);
        assert_eq!(set_at_of(&written), Some(set_at));
        let stored = json_of(&written);
        assert!(stored["oidc"]["client"].get("secret").is_none(), "{stored}");
        assert!(!stored.to_string().contains("idp-s3cret"));
    }

    #[tokio::test]
    async fn the_masked_secret_keeps_the_marker_of_the_live_resource() {
        let kept = [
            (client(None, Some(masked())), hashed_client(42)),
            (provider(None, Some(masked())), stored_provider(42)),
        ];
        for (written, live) in kept {
            let mut written = resource(written);

            assert!(matches!(
                store_secret(&mut written, Some(&live)).await.unwrap(),
                SecretWrite::Keep
            ));
            assert_eq!(set_at_of(&written), Some(42));
        }
    }

    /// What a caller sends cannot name what is stored: a `secret-set-at`
    /// comes only from the live resource, and with no live resource there is
    /// nothing to keep.
    #[tokio::test]
    async fn a_marker_the_caller_sends_is_not_kept() {
        type Written = fn(Option<Value>, Option<Value>) -> Value;
        let kinds: [(Written, fn(i64) -> Resource); 2] =
            [(client, hashed_client), (provider, stored_provider)];

        for (written_as, live) in kinds {
            let copied = shown_secret(&live(42));

            // A create, or an update of a deleted or new id: nothing live.
            let mut written = resource(written_as(None, Some(copied.clone())));
            assert!(matches!(
                store_secret(&mut written, None).await.unwrap(),
                SecretWrite::Delete
            ));
            assert!(secret_elements::secret(&written).is_none());

            // A live resource set at another time keeps its own marker.
            let mut written = resource(written_as(None, Some(copied.clone())));
            store_secret(&mut written, Some(&live(7))).await.unwrap();
            assert_eq!(set_at_of(&written), Some(7));

            // A marker without the masked mark is not a kept secret either.
            let mut marker_only = copied;
            marker_only["extension"].as_array_mut().unwrap().remove(0);
            let mut written = resource(written_as(None, Some(marker_only)));
            assert!(matches!(
                store_secret(&mut written, Some(&live(42))).await.unwrap(),
                SecretWrite::Delete
            ));
            assert!(secret_elements::secret(&written).is_none());
        }
    }

    #[tokio::test]
    async fn no_secret_removes_it() {
        let mut written = resource(client(None, None));
        assert!(matches!(
            store_secret(&mut written, Some(&hashed_client(42)))
                .await
                .unwrap(),
            SecretWrite::Delete
        ));
        assert!(secret_elements::secret(&written).is_none());

        let mut written = resource(provider(None, None));
        assert!(matches!(
            store_secret(&mut written, Some(&stored_provider(42)))
                .await
                .unwrap(),
            SecretWrite::Delete
        ));
        assert!(secret_elements::secret(&written).is_none());
    }

    #[tokio::test]
    async fn a_kept_secret_stored_before_hashing_is_hashed() {
        let live = resource(client(Some(json!("legacy")), None));
        let mut written = resource(client(None, Some(masked())));

        let SecretWrite::PutHash { hash, set_at } =
            store_secret(&mut written, Some(&live)).await.unwrap()
        else {
            panic!("no hash to put");
        };
        let current =
            client_secret::Current::Hash(haste_repository::client_secret_hash::ClientSecretHash {
                hash,
                set_at: client_secret::offset_date_time(set_at),
            });
        assert!(client_secret::matches(&current, Some("legacy")).await);
        assert_eq!(set_at_of(&written), Some(set_at));
        assert!(!json_of(&written).to_string().contains("legacy"));
    }

    #[tokio::test]
    async fn a_kept_identity_provider_secret_still_in_its_resource_leaves_it() {
        let live = resource(provider(Some(json!("legacy")), None));
        let mut written = resource(provider(None, Some(masked())));

        let SecretWrite::PutEncrypted { secret, set_at } =
            store_secret(&mut written, Some(&live)).await.unwrap()
        else {
            panic!("no secret to encrypt");
        };
        assert_eq!(secret.expose_bytes(), b"legacy");
        assert_eq!(set_at_of(&written), Some(set_at));
        assert!(!json_of(&written).to_string().contains("legacy"));
    }

    /// An empty secret reads as an element without one, which no client
    /// could authenticate with: the client has no secret.
    #[tokio::test]
    async fn an_empty_client_secret_is_no_secret() {
        let mut written = resource(client(Some(json!("")), None));
        assert!(matches!(
            store_secret(&mut written, Some(&hashed_client(42)))
                .await
                .unwrap(),
            SecretWrite::Delete
        ));
        assert!(secret_elements::secret(&written).is_none());
    }

    #[tokio::test]
    async fn an_identity_provider_without_oidc_has_no_secret() {
        let mut without = provider(None, None);
        without.as_object_mut().unwrap().remove("oidc");
        let mut written = resource(without);

        assert!(matches!(
            store_secret(&mut written, Some(&stored_provider(42)))
                .await
                .unwrap(),
            SecretWrite::Delete
        ));
    }

    #[test]
    fn writes_and_deletes_of_a_resource_that_holds_a_secret_take_a_transaction() {
        let delete = |resource_type| {
            FHIRRequest::Delete(DeleteRequest::Instance(
                haste_fhir_client::request::FHIRDeleteInstanceRequest {
                    resource_type,
                    id: "x".to_string(),
                },
            ))
        };
        assert!(writes_secret(&delete(AnyResourceType::ClientApplication)));
        assert!(writes_secret(&delete(AnyResourceType::IdentityProvider)));
        assert!(!writes_secret(&delete(AnyResourceType::Patient)));
    }

    #[test]
    fn every_response_is_masked() {
        let mut response = FHIRResponse::Read(haste_fhir_client::request::FHIRReadResponse {
            resource: Some(resource(client(Some(json!("s3cret")), None))),
        });
        mask_response(&mut response);
        let FHIRResponse::Read(read) = response else {
            unreachable!()
        };
        assert_eq!(json_of(&read.resource.unwrap())["_secret"], masked());
    }
}
