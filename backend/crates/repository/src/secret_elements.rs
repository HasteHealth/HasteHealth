//! The secrets two resource types hold: `ClientApplication.secret` and
//! `IdentityProvider.oidc.client.secret`. Neither is stored in its resource.
//!
//! A resource stores its secret [masked](is_masked): no value, a
//! `data-absent-reason` of `masked`, which says that one is set, and the time
//! it was set in the `secret-set-at` extension. What the server keeps of the
//! secret is stored under the same time: a client's as a hash in
//! `client_secret_hash` (see [`crate::client_secret_hash`]), an identity
//! provider's encrypted in `tenant_secret` (see [`crate::tenant_secret`]),
//! since the server sends it to the provider.
//!
//! A stored resource holds no value to hide, so a response shows it as it is
//! stored.
//!
//! This module is the one place that names the two elements. Everything else
//! reaches a secret through it, which `.github/scripts/secret_elements.sh`
//! checks. A secret has a value only in a write, between the request and
//! storage: the server's `SecretElements` middleware takes it out there.

use haste_fhir_model::{
    AnyResourceType, Resource,
    datetime::Instant,
    shared::generated::resources::{ClientApplication, IdentityProvider},
    types::{Extension, ExtensionValueTypeChoice, FHIRCode, FHIRInstant, FHIRString},
};

/// The extension that says why an element has no value.
pub const DATA_ABSENT_REASON: &str = "http://hl7.org/fhir/StructureDefinition/data-absent-reason";

/// The extension that says when a secret was set.
pub const SECRET_SET_AT: &str = "https://haste.health/fhir/StructureDefinition/secret-set-at";

/// The `data-absent-reason` of a value the server holds and does not show.
const MASKED: &str = "masked";

fn is_masked_mark(extension: &Extension) -> bool {
    extension.url == DATA_ABSENT_REASON
        && matches!(
            &extension.value,
            Some(ExtensionValueTypeChoice::Code(code)) if code.value.as_deref() == Some(MASKED)
        )
}

fn masked_mark() -> Extension {
    Extension {
        url: DATA_ABSENT_REASON.to_string(),
        value: Some(ExtensionValueTypeChoice::Code(Box::new(FHIRCode {
            value: Some(MASKED.to_string()),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Whether `element` is a secret as it is stored and shown: no value, and the
/// mark that one is set. A write that sends it back like this keeps the
/// stored secret.
#[must_use]
pub fn is_masked(element: &FHIRString) -> bool {
    element.value.is_none() && element.extension.iter().flatten().any(is_masked_mark)
}

/// When the secret `element` stands for was set, in microseconds since the
/// Unix epoch: the `secret-set-at` it carries. Only the server writes one.
#[must_use]
pub fn set_at(element: &FHIRString) -> Option<i64> {
    element.extension.iter().flatten().find_map(|extension| {
        match (&extension.url, &extension.value) {
            (url, Some(ExtensionValueTypeChoice::Instant(instant))) if url == SECRET_SET_AT => {
                match instant.value.as_ref()? {
                    Instant::Iso8601(at) => Some(at.timestamp_micros()),
                }
            }
            _ => None,
        }
    })
}

/// How a secret set at `set_at` (microseconds since the Unix epoch) is stored
/// in its resource: masked, and when it was set.
#[must_use]
pub fn stored_secret(set_at: i64) -> FHIRString {
    FHIRString {
        extension: Some(vec![
            masked_mark(),
            Extension {
                url: SECRET_SET_AT.to_string(),
                value: Some(ExtensionValueTypeChoice::Instant(Box::new(FHIRInstant {
                    value: chrono::DateTime::from_timestamp_micros(set_at).map(Instant::Iso8601),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ]),
        ..Default::default()
    }
}

/// The secret `client` holds: `None` when it is not set.
#[must_use]
pub fn of_client(client: &ClientApplication) -> Option<&FHIRString> {
    client.secret.as_deref()
}

/// The secret `provider` holds: `None` when it is not set.
#[must_use]
pub fn of_provider(provider: &IdentityProvider) -> Option<&FHIRString> {
    provider.oidc.as_ref()?.client.secret.as_deref()
}

/// The secret `resource` holds: `None` when it is not set, or its type has
/// none.
#[must_use]
pub fn secret(resource: &Resource) -> Option<&FHIRString> {
    match resource.as_version_agnostic::<ClientApplication>() {
        Some(client) => of_client(client),
        None => of_provider(resource.as_version_agnostic::<IdentityProvider>()?),
    }
}

/// Where an identity provider sends its secret: its token endpoint. `None`
/// for a client, whose secret is sent nowhere, and for a provider without
/// `oidc`.
#[must_use]
pub fn sent_to(resource: &Resource) -> Option<&str> {
    resource
        .as_version_agnostic::<IdentityProvider>()?
        .oidc
        .as_ref()?
        .token_endpoint
        .value
        .as_deref()
}

/// [`secret`], to change it. `None` also for an identity provider without
/// `oidc`, which has nowhere to put one.
pub fn secret_mut(resource: &mut Resource) -> Option<&mut Option<Box<FHIRString>>> {
    // Asked by type first: a borrow handed back cannot be tried again.
    match resource.resource_type() {
        AnyResourceType::ClientApplication => resource
            .as_version_agnostic_mut::<ClientApplication>()
            .map(|client| &mut client.secret),
        AnyResourceType::IdentityProvider => resource
            .as_version_agnostic_mut::<IdentityProvider>()?
            .oidc
            .as_mut()
            .map(|oidc| &mut oidc.client.secret),
        _ => None,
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

    fn client(secret: &Value) -> Value {
        json!({
            "resourceType": "ClientApplication",
            "id": "c1",
            "name": "A client",
            "grantType": ["client_credentials"],
            "responseTypes": "token",
            "secret": secret,
        })
    }

    #[test]
    fn a_stored_secret_says_when_it_was_set_to_the_microsecond() {
        let set_at_micros = 1_765_800_000_123_456;
        let element = stored_secret(set_at_micros);

        assert!(is_masked(&element));
        assert_eq!(set_at(&element), Some(set_at_micros));

        // It reads back the same.
        let mut stored = resource(client(&json!(null)));
        *secret_mut(&mut stored).unwrap() = Some(Box::new(element.clone()));
        let written = json_of(&stored);
        assert_eq!(
            written["_secret"]["extension"][1],
            json!({"url": SECRET_SET_AT, "valueInstant": "2025-12-15T12:00:00.123456+00:00"})
        );
        let read: Resource = resource(written);
        assert_eq!(secret(&read).and_then(set_at), Some(set_at_micros));
        assert!(secret(&read).is_some_and(is_masked));
    }

    #[test]
    fn a_secret_set_at_from_another_extension_is_not_read() {
        let mut element = stored_secret(1);
        element.extension.as_mut().unwrap()[1].url = "https://example.org/set-at".to_string();
        assert_eq!(set_at(&element), None);
    }
}
