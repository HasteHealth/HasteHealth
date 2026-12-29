use crate::{
    error::EncryptionError,
    traits::{KeyWrapper, Secret},
};
use aws_sdk_kms::{
    Client,
    config::{BehaviorVersion, Region, timeout::TimeoutConfig},
    error::DisplayErrorContext,
    operation::decrypt::DecryptError,
    primitives::Blob,
};
use haste_fhir_operation_error::OperationOutcomeError;
use std::{future::Future, pin::Pin, time::Duration};
use tokio::sync::OnceCell;

/// How long one request to KMS, with its retries, may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Wraps with a symmetric key in AWS KMS. The platform key never leaves KMS:
/// the data key is sent there to be encrypted and decrypted.
///
/// The context a key is wrapped for is sent as the KMS encryption context,
/// under the name this wrapper was given. KMS decrypts only with the same
/// context again, records it in `CloudTrail`, and a key policy can refer to it.
///
/// A wrapped key is the ciphertext blob KMS returns.
pub struct AwsKmsKeyWrapper {
    key_id: String,
    context_name: &'static str,
    client: OnceCell<Client>,
}

impl AwsKmsKeyWrapper {
    /// `key_id` is the KMS key: its ARN, or a key id or alias of the region
    /// the environment names. It is also this wrapper's
    /// [`KeyWrapper::key_id`], so it has to stay the same text for as long
    /// as the key wraps. `context_name` names the context in the KMS
    /// encryption context, e.g. `tenant`.
    ///
    /// Nothing is read until the first key is wrapped or unwrapped. The
    /// credentials and, unless `key_id` is an ARN, the region then come from
    /// the environment, as for any AWS SDK.
    #[must_use]
    pub fn new(key_id: String, context_name: &'static str) -> Self {
        Self {
            key_id,
            context_name,
            client: OnceCell::new(),
        }
    }

    /// A wrapper that sends its requests through `client`.
    #[must_use]
    pub fn with_client(key_id: String, context_name: &'static str, client: Client) -> Self {
        Self {
            key_id,
            context_name,
            client: OnceCell::new_with(Some(client)),
        }
    }

    async fn client(&self) -> &Client {
        self.client
            .get_or_init(|| async {
                let loader = aws_config::defaults(BehaviorVersion::latest()).timeout_config(
                    TimeoutConfig::builder()
                        .operation_timeout(REQUEST_TIMEOUT)
                        .build(),
                );
                // A key is used in its own region, wherever the server runs.
                let loader = match arn_region(&self.key_id) {
                    Some(region) => loader.region(Region::new(region.to_string())),
                    None => loader,
                };
                Client::new(&loader.load().await)
            })
            .await
    }
}

/// The region of a KMS key ARN: `arn:aws:kms:<region>:<account>:key/<id>`.
fn arn_region(key_id: &str) -> Option<&str> {
    let mut parts = key_id.split(':');
    (parts.next() == Some("arn"))
        .then(|| parts.nth(2))
        .flatten()
        .filter(|region| !region.is_empty())
}

impl KeyWrapper for AwsKmsKeyWrapper {
    fn key_id(&self) -> &str {
        &self.key_id
    }

    fn wrap_key<'a>(
        &'a self,
        key: &'a [u8],
        context: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, OperationOutcomeError>> + Send + 'a>> {
        Box::pin(async move {
            let wrapped = self
                .client()
                .await
                .encrypt()
                .key_id(&self.key_id)
                .plaintext(Blob::new(key))
                .encryption_context(self.context_name, context)
                .send()
                .await
                .map_err(|error| {
                    // What KMS answered names the key and the caller's role:
                    // it goes to the log, not to whoever made the request.
                    tracing::error!(
                        key_id = %self.key_id,
                        error = %DisplayErrorContext(&error),
                        "AWS KMS did not wrap a key"
                    );
                    EncryptionError::KeyWrapFailed(
                        "AWS KMS refused the request or could not be reached".to_string(),
                    )
                })?
                .ciphertext_blob
                .ok_or_else(|| {
                    EncryptionError::KeyWrapFailed("AWS KMS returned no ciphertext".to_string())
                })?;

            Ok(wrapped.into_inner())
        })
    }

    fn unwrap_key<'a>(
        &'a self,
        wrapped_key: &'a [u8],
        context: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Secret, OperationOutcomeError>> + Send + 'a>> {
        Box::pin(async move {
            let key = self
                .client()
                .await
                .decrypt()
                // Named, so KMS refuses a ciphertext of any other key.
                .key_id(&self.key_id)
                .ciphertext_blob(Blob::new(wrapped_key))
                .encryption_context(self.context_name, context)
                .send()
                .await
                .map_err(|error| {
                    tracing::error!(
                        key_id = %self.key_id,
                        error = %DisplayErrorContext(&error),
                        "AWS KMS did not unwrap a key"
                    );
                    EncryptionError::KeyUnwrapFailed(
                        match error.as_service_error() {
                            Some(
                                DecryptError::InvalidCiphertextException(_)
                                | DecryptError::IncorrectKeyException(_),
                            ) => {
                                "it was wrapped for another context or by another platform key, or was altered"
                            }
                            _ => "AWS KMS refused the request or could not be reached",
                        }
                        .to_string(),
                    )
                })?
                .plaintext
                .ok_or_else(|| {
                    EncryptionError::KeyUnwrapFailed("AWS KMS returned no key".to_string())
                })?;

            Ok(Secret::new(key.into_inner()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_sdk_kms::{
        operation::{
            decrypt::{DecryptInput, DecryptOutput},
            encrypt::EncryptOutput,
        },
        types::error::{InvalidCiphertextException, KmsInternalException},
    };
    use aws_smithy_mocks::{MockResponse, Rule, mock, mock_client};

    const KEY_ARN: &str =
        "arn:aws:kms:eu-west-1:111122223333:key/1234abcd-12ab-34cd-56ef-1234567890ab";

    /// What the stand-in for KMS returns as a ciphertext: the key that
    /// encrypted, the encryption context and the plaintext, readable, so a
    /// test sees what a request carried.
    fn sealed(key_id: &str, context: &str, plaintext: &[u8]) -> Vec<u8> {
        [key_id.as_bytes(), b"|", context.as_bytes(), b"|", plaintext].concat()
    }

    fn context_of(context: Option<&std::collections::HashMap<String, String>>) -> String {
        let mut pairs: Vec<_> = context
            .into_iter()
            .flatten()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        pairs.sort();
        pairs.join(",")
    }

    fn encrypt() -> Rule {
        mock!(Client::encrypt).then_compute_output(|request| {
            EncryptOutput::builder()
                .ciphertext_blob(Blob::new(sealed(
                    request.key_id().unwrap_or_default(),
                    &context_of(request.encryption_context()),
                    request.plaintext().map(Blob::as_ref).unwrap_or_default(),
                )))
                .build()
        })
    }

    /// Decrypts what [`encrypt`] returned for the same key and context, as
    /// KMS does, and nothing else.
    fn decrypt() -> Rule {
        mock!(Client::decrypt).then_compute_response(|request: &DecryptInput| {
            let prefix = sealed(
                request.key_id().unwrap_or_default(),
                &context_of(request.encryption_context()),
                b"",
            );
            match request
                .ciphertext_blob()
                .and_then(|blob| blob.as_ref().strip_prefix(prefix.as_slice()))
            {
                Some(plaintext) => MockResponse::Output(
                    DecryptOutput::builder()
                        .plaintext(Blob::new(plaintext))
                        .build(),
                ),
                None => MockResponse::Error(DecryptError::InvalidCiphertextException(
                    InvalidCiphertextException::builder().build(),
                )),
            }
        })
    }

    fn wrapper(key_id: &str, rules: &[&Rule]) -> AwsKmsKeyWrapper {
        AwsKmsKeyWrapper::with_client(
            key_id.to_string(),
            "tenant",
            mock_client!(aws_sdk_kms, rules),
        )
    }

    #[tokio::test]
    async fn round_trips_a_key_through_kms() {
        let (encrypt, decrypt) = (encrypt(), decrypt());
        let wrapper = wrapper(KEY_ARN, &[&encrypt, &decrypt]);
        let key = [9u8; 32];

        let wrapped = wrapper.wrap_key(&key, "tenant-a").await.unwrap();
        // The request named the key and carried the context under its name.
        assert_eq!(wrapped, sealed(KEY_ARN, "tenant=tenant-a", &key));

        let unwrapped = wrapper.unwrap_key(&wrapped, "tenant-a").await.unwrap();
        assert_eq!(unwrapped.expose_bytes(), key);
        assert_eq!((encrypt.num_calls(), decrypt.num_calls()), (1, 1));
    }

    #[test]
    fn is_named_after_its_kms_key() {
        assert_eq!(wrapper(KEY_ARN, &[]).key_id(), KEY_ARN);
    }

    /// A wrapped key copied to another tenant's row does not unwrap there:
    /// the context sent with it is the other tenant's.
    #[tokio::test]
    async fn rejects_another_context() {
        let (encrypt, decrypt) = (encrypt(), decrypt());
        let wrapper = wrapper(KEY_ARN, &[&encrypt, &decrypt]);
        let wrapped = wrapper.wrap_key(&[9u8; 32], "tenant-a").await.unwrap();

        let error = wrapper.unwrap_key(&wrapped, "tenant-b").await.unwrap_err();
        assert!(format!("{error:?}").contains("wrapped for another context"));
    }

    #[tokio::test]
    async fn rejects_another_kms_key() {
        let (encrypt, decrypt) = (encrypt(), decrypt());
        let wrapped = wrapper(KEY_ARN, &[&encrypt])
            .wrap_key(&[9u8; 32], "tenant-a")
            .await
            .unwrap();

        let other = wrapper("alias/another-key", &[&decrypt]);
        assert!(other.unwrap_key(&wrapped, "tenant-a").await.is_err());
    }

    /// What KMS answers stays in the log: the caller learns only that KMS
    /// did not do it.
    #[tokio::test]
    async fn a_failure_of_kms_is_not_passed_on() {
        let encrypt = mock!(Client::encrypt).then_error(|| {
            aws_sdk_kms::operation::encrypt::EncryptError::KmsInternalException(
                KmsInternalException::builder()
                    .message("role arn:aws:iam::111122223333:role/server")
                    .build(),
            )
        });
        let decrypt = mock!(Client::decrypt).then_error(|| {
            DecryptError::KmsInternalException(
                KmsInternalException::builder()
                    .message("role arn:aws:iam::111122223333:role/server")
                    .build(),
            )
        });
        let wrapper = wrapper(KEY_ARN, &[&encrypt, &decrypt]);

        for error in [
            wrapper.wrap_key(&[9u8; 32], "tenant-a").await.unwrap_err(),
            wrapper
                .unwrap_key(b"wrapped", "tenant-a")
                .await
                .unwrap_err(),
        ] {
            let error = format!("{error:?}");
            assert!(error.contains("AWS KMS refused the request or could not be reached"));
            assert!(!error.contains("111122223333"));
        }
    }

    #[test]
    fn the_region_is_the_one_an_arn_names() {
        assert_eq!(arn_region(KEY_ARN), Some("eu-west-1"));
        assert_eq!(
            arn_region("arn:aws:kms:us-east-2:111122223333:alias/tenant-keys"),
            Some("us-east-2")
        );
        // A key id or an alias names none: the environment's region is used.
        assert_eq!(arn_region("1234abcd-12ab-34cd-56ef-1234567890ab"), None);
        assert_eq!(arn_region("alias/tenant-keys"), None);
        assert_eq!(arn_region("arn:aws:kms"), None);
    }
}
