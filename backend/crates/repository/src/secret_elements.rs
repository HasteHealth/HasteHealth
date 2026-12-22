//! The secrets two resource types hold: `ClientApplication.secret` and
//! `IdentityProvider.oidc.client.secret`. Neither is shown to a caller.
//!
//! A secret is shown [masked](mask): no value, and a `data-absent-reason` of
//! `masked`, which says that one is set. Responses are masked, and so is what
//! the search index sees, so no search parameter makes a stored secret a value
//! to search by. A client's secret is stored masked too, with the time it was
//! set in the `secret-set-at` extension; its hash is in `client_secret_hash`
//! (see [`crate::client_secret_hash`]) under the same time. An identity
//! provider's secret is still stored as written, since the server sends it to
//! the provider.

use haste_fhir_model::{
    AnyResourceType, Bundle, FHIRRelease, Resource,
    datetime::Instant,
    shared::generated::resources::{ClientApplication, IdentityProvider},
    types::{Extension, ExtensionValueTypeChoice, FHIRCode, FHIRInstant, FHIRString},
};

mod r4;
mod r5;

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

/// Whether `element` is a secret as it is shown: no value, and the mark that
/// one is set. A write that sends it back like this keeps the stored secret.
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

/// How a client's secret set at `set_at` (microseconds since the Unix epoch)
/// is stored: masked, and when it was set.
#[must_use]
pub fn stored_client_secret(set_at: i64) -> FHIRString {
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

/// The secret `resource` holds: `None` when it is not set, or its type has
/// none.
#[must_use]
pub fn secret(resource: &Resource) -> Option<&FHIRString> {
    match resource.as_version_agnostic::<ClientApplication>() {
        Some(client) => client.secret.as_deref(),
        None => resource
            .as_version_agnostic::<IdentityProvider>()?
            .oidc
            .as_ref()?
            .client
            .secret
            .as_deref(),
    }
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

fn mask_element(element: &mut FHIRString) {
    if element.value.take().is_some() && !is_masked(element) {
        element
            .extension
            .get_or_insert_with(Vec::new)
            .push(masked_mark());
    }
}

fn mask_client(client: &mut ClientApplication) {
    if let Some(element) = client.secret.as_deref_mut() {
        mask_element(element);
    }
}

fn mask_provider(provider: &mut IdentityProvider) {
    if let Some(element) = provider
        .oidc
        .as_mut()
        .and_then(|oidc| oidc.client.secret.as_deref_mut())
    {
        mask_element(element);
    }
}

/// A release's `mask`, written once: every release's Bundle and Parameters
/// carry resources alike. `$r` is the release's generated resources and
/// `$release` its `Resource` variant.
macro_rules! release_mask {
    ($r:ident, $release:ident) => {
        fn mask_parameters(parameters: &mut [$r::ParametersParameter]) {
            for parameter in parameters {
                if let Some(resource) = parameter.resource.as_deref_mut() {
                    mask_resource(resource);
                }
                if let Some(parts) = &mut parameter.part {
                    mask_parameters(parts);
                }
            }
        }

        fn mask_resource(resource: &mut $r::Resource) {
            match resource {
                $r::Resource::ClientApplication(client) => super::mask_client(client),
                $r::Resource::IdentityProvider(provider) => super::mask_provider(provider),
                $r::Resource::Bundle(bundle) => bundle
                    .entry
                    .iter_mut()
                    .flatten()
                    .filter_map(|entry| entry.resource.as_deref_mut())
                    .for_each(mask_resource),
                $r::Resource::Parameters(parameters) => {
                    if let Some(parameters) = &mut parameters.parameter {
                        mask_parameters(parameters);
                    }
                }
                _ => {}
            }
        }

        /// Masks `resource`, of this release, and the resources it carries.
        pub(super) fn mask(resource: &mut haste_fhir_model::Resource) {
            if let haste_fhir_model::Resource::$release(resource) = resource {
                mask_resource(resource);
            }
        }
    };
}
use release_mask;

/// Shows the secret `resource` holds as masked, and those of the resources a
/// Bundle or Parameters carries. Other resources are left as they are.
pub fn mask(resource: &mut Resource) {
    match resource.release() {
        FHIRRelease::R4 => r4::mask(resource),
        FHIRRelease::R5 => r5::mask(resource),
    }
}

/// [`mask`] for every resource `bundle` carries.
pub fn mask_bundle(bundle: &mut Bundle) {
    for resource in bundle
        .entry
        .iter_mut()
        .flatten()
        .filter_map(|entry| entry.resource.as_deref_mut())
    {
        mask(resource);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::Json;
    use serde_json::{Value, json};

    fn resource_of(release: FHIRRelease, json: Value) -> Resource {
        release.parse_any_type_value(json).unwrap()
    }

    fn resource(json: Value) -> Resource {
        resource_of(FHIRRelease::R4, json)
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
    fn a_secret_is_shown_masked() {
        let mut shown = resource(client(&json!("s3cret")));
        mask(&mut shown);

        let shown = json_of(&shown);
        assert!(shown.get("secret").is_none());
        assert_eq!(
            shown["_secret"],
            json!({"extension": [{"url": DATA_ABSENT_REASON, "valueCode": "masked"}]})
        );
    }

    #[test]
    fn a_stored_client_secret_says_when_it_was_set_to_the_microsecond() {
        let set_at_micros = 1_765_800_000_123_456;
        let element = stored_client_secret(set_at_micros);

        assert!(is_masked(&element));
        assert_eq!(set_at(&element), Some(set_at_micros));

        // Masking it again changes nothing, and it reads back the same.
        let mut stored = resource(client(&json!(null)));
        *secret_mut(&mut stored).unwrap() = Some(Box::new(element.clone()));
        mask(&mut stored);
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
        let mut element = stored_client_secret(1);
        element.extension.as_mut().unwrap()[1].url = "https://example.org/set-at".to_string();
        assert_eq!(set_at(&element), None);
    }

    #[test]
    fn secrets_inside_bundles_and_parameters_are_masked() {
        let provider = json!({
            "resourceType": "IdentityProvider",
            "id": "i1",
            "name": "A provider",
            "status": "active",
            "accessType": "oidc",
            "oidc": {
                "authorization_endpoint": "https://idp.example/authorize",
                "token_endpoint": "https://idp.example/token",
                "client": {"clientId": "haste", "secret": "idp-s3cret"},
            },
        });
        let carried = json!({
            "resourceType": "Parameters",
            "parameter": [
                {"name": "client", "resource": client(&json!("s3cret"))},
                {"name": "nested", "part": [{"name": "provider", "resource": provider}]},
                {"name": "bundle", "resource": {
                    "resourceType": "Bundle",
                    "type": "collection",
                    "entry": [{"resource": client(&json!("s3cret"))}],
                }},
            ],
        });

        for release in FHIRRelease::ALL {
            let mut parameters = resource_of(*release, carried.clone());
            mask(&mut parameters);

            let shown = json_of(&parameters).to_string();
            assert!(!shown.contains("s3cret"), "{release:?}: {shown}");
            assert_eq!(
                shown.matches("\"masked\"").count(),
                3,
                "{release:?}: {shown}"
            );
        }
    }
}
