use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use rand::rngs::SysRng;
use rsa::{
    PrivateKey,
    pkcs1::{DecodeRsaPrivateKey, EncodeRsaPrivateKey, EncodeRsaPublicKey},
    pkcs8::LineEnding,
    traits::PublicKeyParts,
};
use sha1::{Digest, Sha1};
use std::{path::Path, sync::Arc};
use walkdir::{DirEntry, WalkDir};

use crate::{
    auth_n::certificates::{
        JSONWebKey, JSONWebKeyAlgorithm, JSONWebKeySet, JSONWebKeyType,
        traits::{CertificationProvider, DecodingKey, EncodingKey},
    },
    config::ServerConfig,
};

fn derive_kid(cert_path: &Path) -> String {
    let file_name = Path::file_stem(cert_path)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let chunks = file_name.split("_").collect::<Vec<&str>>();
    chunks.first().unwrap().to_string()
}

fn get_sorted_private_cert_paths(config: &ServerConfig) -> Vec<DirEntry> {
    let certificate_dir = &config.certification_dir;

    let cert_dir: &Path = Path::new(&certificate_dir);
    let walker = WalkDir::new(cert_dir).into_iter();
    let mut entries = walker
        .filter_map(|e| e.ok())
        .filter(|e| e.metadata().unwrap().is_file())
        .filter(|e| e.file_name().to_str().unwrap().ends_with(".pem"))
        .collect::<Vec<DirEntry>>();

    entries.sort_by(|a, b| {
        let a_chunks = Path::file_stem(a.path())
            .unwrap()
            .to_str()
            .unwrap()
            .split("_")
            .collect::<Vec<&str>>();
        let b_chunks = Path::file_stem(b.path())
            .unwrap()
            .to_str()
            .unwrap()
            .split("_")
            .collect::<Vec<&str>>();

        let date_a =
            chrono::NaiveDate::parse_from_str(a_chunks.get(1).unwrap(), "%Y-%m-%d").unwrap();
        let date_b =
            chrono::NaiveDate::parse_from_str(b_chunks.get(1).unwrap(), "%Y-%m-%d").unwrap();

        // latest first.
        date_b.cmp(&date_a)
    });

    entries
}

fn create_jwk_set(
    certificate_entries: &Vec<DirEntry>,
) -> Result<JSONWebKeySet, OperationOutcomeError> {
    let mut jsonweb_key_set = JSONWebKeySet { keys: vec![] };

    for certification_entry in certificate_entries.iter() {
        let cert_path = certification_entry.path();
        let rsa_private =
            PrivateKey::from_pkcs1_pem(&std::fs::read_to_string(cert_path).unwrap()).unwrap();
        let rsa_public_key = rsa_private.to_public_key();

        let mut hasher = Sha1::new();
        hasher.update(rsa_public_key.to_pkcs1_der().unwrap().as_bytes());
        let x5t = hasher.finalize();

        jsonweb_key_set.keys.push(JSONWebKey {
            kid: derive_kid(cert_path),
            alg: JSONWebKeyAlgorithm::RS256,
            kty: JSONWebKeyType::RSA,
            e: URL_SAFE_NO_PAD.encode(rsa_public_key.e().to_be_bytes_trimmed_vartime()),
            n: URL_SAFE_NO_PAD.encode(rsa_public_key.n().to_be_bytes_trimmed_vartime()),
            x5t: Some(URL_SAFE_NO_PAD.encode(x5t)),
        });
    }

    Ok(jsonweb_key_set)
}

fn create_decoding_keys(
    certificate_entries: &Vec<DirEntry>,
) -> Result<Vec<DecodingKey>, OperationOutcomeError> {
    let mut decoding_keys = vec![];

    for certification_entry in certificate_entries.iter() {
        let cert_path = certification_entry.path();
        let rsa_private =
            PrivateKey::from_pkcs1_pem(&std::fs::read_to_string(cert_path).unwrap()).unwrap();

        let rsa_public_key = rsa_private.to_public_key();

        let decoding_key = jsonwebtoken::DecodingKey::from_rsa_pem(
            rsa_public_key
                .to_pkcs1_pem(LineEnding::default())
                .unwrap()
                .as_bytes(),
        )
        .unwrap();

        decoding_keys.push(DecodingKey {
            kid: derive_kid(cert_path),
            decoding_key,
        });
    }

    Ok(decoding_keys)
}

/// Latest key is first. this is set by date_b.cmp(&date_a) in get_sorted_private_cert_paths
fn get_encoding_keys(
    certificate_entries: &Vec<DirEntry>,
) -> Result<Vec<EncodingKey>, OperationOutcomeError> {
    let mut encoding_keys = vec![];

    for certification_entry in certificate_entries.iter() {
        let cert_path = certification_entry.path();
        let encoding_key =
            jsonwebtoken::EncodingKey::from_rsa_pem(&std::fs::read(cert_path).unwrap()).unwrap();

        encoding_keys.push(EncodingKey {
            kid: derive_kid(cert_path),
            encoding_key,
        });
    }

    Ok(encoding_keys)
}

/// Writes a new private key file that only the server's own user can read.
fn write_private_key(path: &Path, pem: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(path)?, pem.as_bytes())
}

/// Takes a key file written before keys were created private away from the
/// group and other users. One the server does not own stays as it is.
#[cfg(unix)]
fn restrict_to_owner(path: &Path) {
    use std::os::unix::fs::PermissionsExt;

    let open_to_others =
        std::fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o077 != 0);
    if open_to_others
        && let Err(error) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
    {
        tracing::warn!(
            %error,
            path = %path.display(),
            "A signing key file is readable by other users and could not be restricted."
        );
    }
}

fn create_certifications_if_needed(config: &ServerConfig) -> Result<(), OperationOutcomeError> {
    let certificate_dir = &config.certification_dir;
    let cert_dir: &Path = Path::new(&certificate_dir);

    let private_key_files = get_sorted_private_cert_paths(config);

    // If no private key than write.
    if private_key_files.is_empty() {
        let mut rng = SysRng;
        let bits: usize = 2048;

        // Use rfc 3339 format for date. Same as time_rotating.id.
        let date = chrono::Utc::now();
        let date2 = date + chrono::Days::new(5);

        let private_key_file_name1 = format!("k1_{}.pem", date.format("%Y-%m-%d"));
        let private_key_file_name2 = format!("k2_{}.pem", date2.format("%Y-%m-%d"));

        let priv_key1 = PrivateKey::new(&mut rng, bits).expect("failed to generate a key");
        let priv_key2 = PrivateKey::new(&mut rng, bits).expect("failed to generate a key");

        std::fs::create_dir_all(cert_dir).unwrap();
        write_private_key(
            &cert_dir.join(private_key_file_name1),
            &priv_key1.to_pkcs1_pem(LineEnding::default()).unwrap(),
        )
        .map_err(|e| OperationOutcomeError::fatal(IssueType::exception(), e.to_string()))?;
        write_private_key(
            &cert_dir.join(private_key_file_name2),
            &priv_key2.to_pkcs1_pem(LineEnding::default()).unwrap(),
        )
        .map_err(|e| OperationOutcomeError::fatal(IssueType::exception(), e.to_string()))?;
    }

    #[cfg(unix)]
    private_key_files
        .iter()
        .for_each(|key| restrict_to_owner(key.path()));

    Ok(())
}

pub struct LocalCertifications {
    decoding_key: Arc<Vec<DecodingKey>>,
    encoding_keys: Arc<Vec<EncodingKey>>,
    jwk_set: Arc<JSONWebKeySet>,
}

impl LocalCertifications {
    pub fn new(config: &ServerConfig) -> Result<Self, OperationOutcomeError> {
        create_certifications_if_needed(config)?;

        let private_certificate_entries = get_sorted_private_cert_paths(config);

        Ok(LocalCertifications {
            decoding_key: Arc::new(create_decoding_keys(&private_certificate_entries)?),
            encoding_keys: Arc::new(get_encoding_keys(&private_certificate_entries)?),
            jwk_set: Arc::new(create_jwk_set(&private_certificate_entries)?),
        })
    }
}

impl CertificationProvider for LocalCertifications {
    fn decoding_key<'a>(&'a self, kid: &str) -> Result<&'a DecodingKey, OperationOutcomeError> {
        self.decoding_key
            .iter()
            .find(|d| d.kid == kid)
            .ok_or_else(|| {
                OperationOutcomeError::error(
                    IssueType::exception(),
                    format!("No decoding key found for kid: '{}'", kid),
                )
            })
    }

    fn encoding_key(&self) -> Result<&EncodingKey, OperationOutcomeError> {
        self.encoding_keys.first().ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::exception(),
                "No encoding key available".to_string(),
            )
        })
    }

    fn jwk_set(&self) -> Arc<JSONWebKeySet> {
        self.jwk_set.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_keys_publish_a_jwks_that_verifies_their_tokens() {
        let certification_dir =
            std::env::temp_dir().join(format!("haste-local-certs-{}", std::process::id()));
        let config = ServerConfig {
            certification_dir: certification_dir.clone(),
            ..ServerConfig::default()
        };

        let certifications = LocalCertifications::new(&config).unwrap();
        std::fs::remove_dir_all(&certification_dir).unwrap();

        let jwk_set = certifications.jwk_set();
        assert_eq!(jwk_set.keys.len(), 2);
        for key in &jwk_set.keys {
            // RFC 7518 6.3.1: unsigned big-endian bytes without leading zero octets.
            assert_eq!(key.e, "AQAB");
            let n = URL_SAFE_NO_PAD.decode(&key.n).unwrap();
            assert_eq!(n.len(), 256);
            assert_ne!(n[0], 0);
        }

        let encoding_key = certifications.encoding_key().unwrap();
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
        header.kid = Some(encoding_key.kid.clone());
        let token = jsonwebtoken::encode(
            &header,
            &serde_json::json!({ "sub": "test", "exp": 4_102_444_800u64 }),
            &encoding_key.encoding_key,
        )
        .unwrap();

        let jwk = jwk_set
            .keys
            .iter()
            .find(|key| key.kid == encoding_key.kid)
            .unwrap();
        let decoding_key = jsonwebtoken::DecodingKey::from_rsa_components(&jwk.n, &jwk.e).unwrap();
        jsonwebtoken::decode::<serde_json::Value>(
            &token,
            &decoding_key,
            &jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256),
        )
        .unwrap();
    }
}
