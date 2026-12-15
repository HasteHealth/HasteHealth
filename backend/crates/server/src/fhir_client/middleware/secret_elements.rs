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
//! A client's new secret is hashed into `client_secret_hash` and the client
//! keeps only the marker of when it was set. Its hash is written, kept or
//! deleted in the same transaction as the client, after storage, which is
//! when a new client has its id. Deleting a client deletes its hash. Even a
//! hash left behind is never used: it counts only for a client whose marker
//! names it (see [`crate::auth_n::client_secret`]).
//!
//! An identity provider's secret is still stored as written.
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
};
use haste_fhir_client::request::{
    DeleteRequest, DeleteResponse, FHIRPatchResponse, FHIRRequest, FHIRResponse,
    FHIRUpdateInstanceRequest, HistoryResponse, InvokeResponse, SearchResponse, UpdateRequest,
};
use haste_fhir_model::{
    AnyResourceType, Resource, r4::generated::resources as r4, terminology::IssueType,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::ResourceId;
use haste_repository::{
    client_secret_hash::ClientSecretHashProvider,
    fhir::FHIRRepository,
    secret_elements::{self, mask, mask_bundle},
};
use std::sync::Arc;

pub struct SecretElements;

fn holds_secret(resource_type: AnyResourceType) -> bool {
    matches!(
        resource_type,
        AnyResourceType::ClientApplication | AnyResourceType::IdentityProvider
    )
}

/// What a client's write does to its hash, once storage has written it.
enum HashWrite {
    /// A new secret: its hash, under the time in the client's marker.
    Put { hash: String, set_at: i64 },
    /// The client kept its secret, and its hash stays.
    Keep,
    /// The client has no secret: whatever hash its id has goes.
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

/// A client's secret as it is to be stored, and what that does to its hash.
async fn store_client_secret(
    written: &mut r4::ClientApplication,
    replaced: Option<&Resource>,
) -> Result<HashWrite, OperationOutcomeError> {
    // The secret the write sends, the one it keeps, or none.
    let secret = match written.secret.as_deref() {
        Some(element) if element.value.is_some() => element.value.clone(),
        Some(element) if secret_elements::is_masked(element) => {
            let kept = replaced.and_then(secret_elements::secret).cloned();
            match kept {
                // Its hash is stored: the marker that names it stays.
                Some(kept) if secret_elements::set_at(&kept).is_some() => {
                    written.secret = Some(Box::new(kept));
                    return Ok(HashWrite::Keep);
                }
                // A secret stored before hashing is hashed now.
                Some(kept) => kept.value.filter(|secret| !secret.is_empty()),
                None => None,
            }
        }
        // No secret, or an element without one.
        _ => None,
    };

    let Some(secret) = secret else {
        written.secret = None;
        return Ok(HashWrite::Delete);
    };

    let hash = client_secret::hash(secret).await?;
    let set_at = client_secret::now();
    written.secret = Some(Box::new(secret_elements::stored_client_secret(set_at)));
    Ok(HashWrite::Put { hash, set_at })
}

/// An identity provider's secret as it is to be stored: the one it sends, as
/// sent, or the one it keeps.
fn store_provider_secret(written: &mut Resource, replaced: Option<&Resource>) {
    let keeps = keeps_secret(written);
    let Some(slot) = secret_elements::secret_mut(written) else {
        return;
    };

    if keeps {
        *slot = replaced
            .and_then(secret_elements::secret)
            .filter(|kept| kept.value.is_some())
            .cloned()
            .map(Box::new);
    }
}

/// Gives `written` the secret to store, keeping the one of `replaced` when it
/// sends the masked secret back. For a client, says what becomes of its hash.
async fn store_secret(
    written: &mut Resource,
    replaced: Option<&Resource>,
) -> Result<Option<HashWrite>, OperationOutcomeError> {
    match written {
        Resource::R4(r4::Resource::ClientApplication(client)) => {
            store_client_secret(client, replaced).await.map(Some)
        }
        written @ Resource::R4(_) => {
            store_provider_secret(written, replaced);
            Ok(None)
        }
    }
}

/// `request`, a write of a resource that holds a secret, made ready to store:
/// a patch is applied to what the caller was shown and becomes an update.
/// Returns it with what becomes of a client's hash, and whether it was a patch.
async fn prepare<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    request: FHIRRequest,
) -> Result<(FHIRRequest, Option<HashWrite>, bool), OperationOutcomeError> {
    match request {
        FHIRRequest::Create(mut create) => {
            let write = store_secret(&mut create.resource, None).await?;
            Ok((FHIRRequest::Create(create), write, false))
        }
        FHIRRequest::Update(UpdateRequest::Instance(mut update)) => {
            let replaced = replaced(state, ctx, &update.resource, Some(&update.id)).await?;
            let write = store_secret(&mut update.resource, replaced.as_ref()).await?;
            Ok((
                FHIRRequest::Update(UpdateRequest::Instance(update)),
                write,
                false,
            ))
        }
        FHIRRequest::Update(UpdateRequest::Conditional(mut update)) => {
            let id = update.resource.id().clone();
            let replaced = replaced(state, ctx, &update.resource, id.as_deref()).await?;
            let write = store_secret(&mut update.resource, replaced.as_ref()).await?;
            Ok((
                FHIRRequest::Update(UpdateRequest::Conditional(update)),
                write,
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
                write,
                true,
            ))
        }
        other => Ok((other, None, false)),
    }
}

/// The id of the client a write stored.
fn stored_id(response: &FHIRResponse) -> Option<&str> {
    match response {
        FHIRResponse::Create(create) => create.resource.id().as_deref(),
        FHIRResponse::Update(update) => update.resource.id().as_deref(),
        _ => None,
    }
}

/// Writes, keeps or deletes the hash of the client `response` stored.
async fn write_hash<B: Backend>(
    state: &ClientState<B>,
    ctx: &ServerCTX<B>,
    response: &FHIRResponse,
    write: HashWrite,
) -> Result<(), OperationOutcomeError> {
    let id = stored_id(response).ok_or_else(|| {
        OperationOutcomeError::fatal(
            IssueType::exception(),
            "A ClientApplication was written without an id.".to_string(),
        )
    })?;

    match write {
        HashWrite::Put { hash, set_at } => {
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
        HashWrite::Keep => Ok(()),
        HashWrite::Delete => state
            .repo
            .delete_client_secret_hash(&ctx.tenant, &ctx.project, id)
            .await
            .map(|_| ()),
    }
}

/// Stores a write of a resource that holds a secret, and a client's hash
/// with it.
async fn write<'a, B: Backend>(
    state: &'a ClientState<B>,
    ctx: Arc<ServerCTX<B>>,
    request: FHIRRequest,
    next: Next<'a, B>,
) -> Result<FHIRResponse, OperationOutcomeError> {
    // A client's id once it is deleted: its hash goes with it.
    let deleted_client = match &request {
        FHIRRequest::Delete(DeleteRequest::Instance(delete))
            if delete.resource_type == AnyResourceType::ClientApplication =>
        {
            Some(delete.id.clone())
        }
        _ => None,
    };

    let (request, hash_write, patched) = prepare(state, &ctx, request).await?;
    let response = next.run(state, ctx.clone(), request).await?;

    if let Some(id) = deleted_client {
        state
            .repo
            .delete_client_secret_hash(&ctx.tenant, &ctx.project, &id)
            .await?;
    }
    if let Some(hash_write) = hash_write {
        write_hash(state, &ctx, &response, hash_write).await?;
    }

    Ok(match response {
        FHIRResponse::Update(update) if patched => FHIRResponse::Patch(FHIRPatchResponse {
            resource: update.resource,
        }),
        other => other,
    })
}

/// Whether `request` writes or deletes a client, which has to happen in one
/// transaction with its hash.
fn writes_client(request: &FHIRRequest) -> bool {
    let resource_type = match request {
        FHIRRequest::Create(create) => &create.resource_type,
        FHIRRequest::Update(UpdateRequest::Instance(update)) => &update.resource_type,
        FHIRRequest::Update(UpdateRequest::Conditional(update)) => &update.resource_type,
        FHIRRequest::Patch(patch) => &patch.resource_type,
        FHIRRequest::Delete(DeleteRequest::Instance(delete)) => &delete.resource_type,
        _ => return false,
    };
    *resource_type == AnyResourceType::ClientApplication
}

/// Whether `request` writes a resource that holds a secret.
fn writes_secret(request: &FHIRRequest) -> bool {
    match request {
        FHIRRequest::Create(create) => holds_secret(create.resource_type),
        FHIRRequest::Update(UpdateRequest::Instance(update)) => holds_secret(update.resource_type),
        FHIRRequest::Update(UpdateRequest::Conditional(update)) => {
            holds_secret(update.resource_type)
        }
        FHIRRequest::Patch(patch) => holds_secret(patch.resource_type),
        _ => writes_client(request),
    }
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
            let mut response = if writes_client(&request) {
                write_in_transaction(state, ctx, request, next).await?
            } else if writes_secret(&request) {
                write(state, ctx, request, next).await?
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
    use serde_json::{Value, json};

    fn resource(json: Value) -> Resource {
        Resource::R4(serde_json::from_value(json).unwrap())
    }

    fn json_of(resource: &Resource) -> Value {
        serde_json::to_value(resource).unwrap()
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
            Some(Box::new(secret_elements::stored_client_secret(set_at)));
        stored
    }

    fn set_at_of(resource: &Resource) -> Option<i64> {
        secret_elements::secret(resource).and_then(secret_elements::set_at)
    }

    #[tokio::test]
    async fn a_new_client_secret_is_hashed_and_only_its_marker_stored() {
        let mut written = resource(client(Some(json!("s3cret")), None));
        let before = client_secret::now();

        let Some(HashWrite::Put { hash, set_at }) = store_secret(&mut written, None).await.unwrap()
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
    async fn the_masked_secret_keeps_the_marker_of_the_live_client() {
        let live = hashed_client(42);
        let mut written = resource(client(None, Some(masked())));

        assert!(matches!(
            store_secret(&mut written, Some(&live)).await.unwrap(),
            Some(HashWrite::Keep)
        ));
        assert_eq!(set_at_of(&written), Some(42));
    }

    /// What a caller sends cannot name a hash: a `secret-set-at` comes only
    /// from the live client, and with no live client there is nothing to keep.
    #[tokio::test]
    async fn a_marker_the_caller_sends_is_not_kept() {
        let copied = json_of(&hashed_client(42))["_secret"].clone();

        // A create, or an update of a deleted or new id: no live client.
        let mut written = resource(client(None, Some(copied.clone())));
        assert!(matches!(
            store_secret(&mut written, None).await.unwrap(),
            Some(HashWrite::Delete)
        ));
        assert!(secret_elements::secret(&written).is_none());

        // A live client set at another time keeps its own marker.
        let mut written = resource(client(None, Some(copied)));
        store_secret(&mut written, Some(&hashed_client(7)))
            .await
            .unwrap();
        assert_eq!(set_at_of(&written), Some(7));

        // A marker without the masked mark is not a kept secret either.
        let mut marker_only = json_of(&hashed_client(42))["_secret"].clone();
        marker_only["extension"].as_array_mut().unwrap().remove(0);
        let mut written = resource(client(None, Some(marker_only)));
        assert!(matches!(
            store_secret(&mut written, Some(&hashed_client(42)))
                .await
                .unwrap(),
            Some(HashWrite::Delete)
        ));
        assert!(secret_elements::secret(&written).is_none());
    }

    #[tokio::test]
    async fn no_secret_removes_it() {
        let mut written = resource(client(None, None));
        assert!(matches!(
            store_secret(&mut written, Some(&hashed_client(42)))
                .await
                .unwrap(),
            Some(HashWrite::Delete)
        ));
        assert!(secret_elements::secret(&written).is_none());
    }

    #[tokio::test]
    async fn a_kept_secret_stored_before_hashing_is_hashed() {
        let live = resource(client(Some(json!("legacy")), None));
        let mut written = resource(client(None, Some(masked())));

        let Some(HashWrite::Put { hash, set_at }) =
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

    /// An empty secret reads as an element without one, which no client
    /// could authenticate with: the client has no secret.
    #[tokio::test]
    async fn an_empty_client_secret_is_no_secret() {
        let mut written = resource(client(Some(json!("")), None));
        assert!(matches!(
            store_secret(&mut written, Some(&hashed_client(42)))
                .await
                .unwrap(),
            Some(HashWrite::Delete)
        ));
        assert!(secret_elements::secret(&written).is_none());
    }

    #[tokio::test]
    async fn an_identity_provider_secret_is_stored_as_sent_or_kept() {
        let live = resource(provider(Some(json!("idp-s3cret")), None));

        let mut written = resource(provider(None, Some(masked())));
        assert!(
            store_secret(&mut written, Some(&live))
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(json_of(&written), json_of(&live));

        // Nothing live to keep: no secret.
        let mut written = resource(provider(None, Some(masked())));
        store_secret(&mut written, None).await.unwrap();
        assert!(secret_elements::secret(&written).is_none());

        let mut written = resource(provider(Some(json!("new")), None));
        store_secret(&mut written, Some(&live)).await.unwrap();
        assert_eq!(json_of(&written)["oidc"]["client"]["secret"], json!("new"));
    }

    #[test]
    fn only_client_writes_and_deletes_take_a_transaction() {
        let delete = |resource_type| {
            FHIRRequest::Delete(DeleteRequest::Instance(
                haste_fhir_client::request::FHIRDeleteInstanceRequest {
                    resource_type,
                    id: "x".to_string(),
                },
            ))
        };
        assert!(writes_client(&delete(AnyResourceType::ClientApplication)));
        assert!(!writes_client(&delete(AnyResourceType::IdentityProvider)));
        assert!(!writes_client(&delete(AnyResourceType::Patient)));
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
