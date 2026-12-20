//! Schema and on-disk persistence for named server connection profiles
//! (`~/.haste_health/config.toml`). The `profile` *command* (create/delete/list profiles)
//! lives in [`crate::commands::profile`]; this module only owns the data.
//!
//! Secret material (client secrets, cached OAuth tokens) is never stored here — see
//! [`crate::cli::secrets`] — so this file is safe to inspect, back up, or share.

use haste_fhir_model::FHIRRelease;
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::path::PathBuf;

/// Scope a client-credentials profile requests when it doesn't store one.
pub(crate) const DEFAULT_CLIENT_CREDENTIALS_SCOPE: &str = "openid system/*.*";

#[derive(Serialize, Deserialize, Debug, Default)]
pub(crate) struct CliConfiguration {
    pub(crate) active_profile: Option<String>,
    pub(crate) profiles: Vec<Profile>,
}

impl CliConfiguration {
    pub(crate) fn current_profile(&self) -> Option<&Profile> {
        if let Some(active_profile_id) = self.active_profile.as_ref() {
            self.profiles.iter().find(|p| &p.name == active_profile_id)
        } else {
            None
        }
    }

    /// The active profile, or an error saying how to pick or create one.
    pub(crate) fn require_current_profile(&self) -> Result<&Profile, OperationOutcomeError> {
        self.current_profile().ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                "No active profile. Pick one with `haste-health profile use`, or create one with `haste-health profile create`."
                    .to_string(),
            )
        })
    }
}

/// The release of a profile that names none. Profiles written before they
/// named one were all of R4 servers.
pub(crate) const DEFAULT_FHIR_VERSION: FHIRRelease = FHIRRelease::R4;

/// A named connection to a FHIR server plus how the CLI should authenticate to it.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct Profile {
    pub(crate) name: String,
    /// The FHIR API's base URL. Files written before it was named for no
    /// version call it `r4_url`.
    #[serde(alias = "r4_url")]
    pub(crate) fhir_url: String,
    /// The release the server speaks at `fhir_url`. What the CLI reads and
    /// writes through the profile is of it.
    #[serde(default = "default_fhir_version", with = "release_name")]
    pub(crate) fhir_version: FHIRRelease,
    pub(crate) oidc_discovery_uri: String,
    pub(crate) auth: ProfileAuth,
}

fn default_fhir_version() -> FHIRRelease {
    DEFAULT_FHIR_VERSION
}

/// The release named `name`, as [`FHIRRelease::name`] gives it (`r4`).
pub(crate) fn release_named(name: &str) -> Option<FHIRRelease> {
    FHIRRelease::ALL
        .iter()
        .copied()
        .find(|release| release.name() == name)
}

/// A release in the config file, by its name (`r4`).
mod release_name {
    use super::{Deserialize, Deserializer, Error, FHIRRelease, Serializer, release_named};

    // serde's `with` hands the field over by reference.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub(super) fn serialize<S: Serializer>(
        release: &FHIRRelease,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(release.name())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<FHIRRelease, D::Error> {
        let name = String::deserialize(deserializer)?;
        release_named(&name).ok_or_else(|| {
            let names: Vec<&str> = FHIRRelease::ALL.iter().map(|r| r.name()).collect();
            D::Error::custom(format!(
                "unknown FHIR version '{name}', expected one of {}",
                names.join(", ")
            ))
        })
    }
}

/// How the CLI authenticates for a given profile. Any secret values (client secret,
/// cached tokens) live in the separate secrets file, keyed by profile name.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) enum ProfileAuth {
    /// A confidential (server-to-server) client authenticated with a client secret.
    ClientCredentails {
        client_id: String,
        /// Scope to request; `None` requests `openid system/*.*`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<String>,
    },
    /// A public (no secret) OIDC client authenticated by a human via the browser-based
    /// authorization_code + PKCE flow. Run `haste-health login` to obtain tokens.
    AuthorizationCode {
        client_id: String,
        redirect_uri: String,
        scope: String,
    },
    Basic {
        username: String,
    },
    /// No authentication; requests are sent unauthenticated.
    Public {},
}

pub(crate) fn read_existing_config(
    location: &PathBuf,
) -> Result<CliConfiguration, OperationOutcomeError> {
    let config_str = std::fs::read_to_string(location).map_err(|_| {
        OperationOutcomeError::error(
            IssueType::exception(),
            format!(
                "Failed to read config file at location '{}'",
                location.to_string_lossy()
            ),
        )
    })?;

    toml::from_str::<CliConfiguration>(&config_str).map_err(|_| {
        OperationOutcomeError::error(
            IssueType::exception(),
            format!(
                "Failed to parse config file at location '{}'",
                location.to_string_lossy()
            ),
        )
    })
}

/// Loads the config file, creating a default one on disk if it doesn't exist yet.
pub(crate) fn load_config(location: &PathBuf) -> CliConfiguration {
    if let Ok(config) = read_existing_config(location) {
        return config;
    }

    let config = CliConfiguration::default();
    write_config(location, &config).expect("Failed to write default config file");
    config
}

pub(crate) fn write_config(
    location: &PathBuf,
    config: &CliConfiguration,
) -> Result<(), OperationOutcomeError> {
    std::fs::write(location, toml::to_string(config).unwrap()).map_err(|_| {
        OperationOutcomeError::error(
            IssueType::exception(),
            format!(
                "Failed to write config file at location '{}'",
                location.to_string_lossy()
            ),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A profile as files written before profiles named their version hold it.
    const UNVERSIONED: &str = r#"
active_profile = "local"

[[profiles]]
name = "local"
r4_url = "http://localhost:3000/fhir/r4"
oidc_discovery_uri = ""

[profiles.auth.Public]
"#;

    fn with_version(version: &str) -> String {
        UNVERSIONED.replace(
            "r4_url = ",
            &format!("fhir_version = \"{version}\"\nfhir_url = "),
        )
    }

    #[test]
    fn a_profile_without_a_version_is_r4_and_keeps_its_url() {
        let config: CliConfiguration = toml::from_str(UNVERSIONED).unwrap();
        assert_eq!(config.profiles[0].fhir_url, "http://localhost:3000/fhir/r4");
        assert_eq!(config.profiles[0].fhir_version, FHIRRelease::R4);

        // Written back, both are under their own keys.
        let written = toml::to_string(&config).unwrap();
        assert!(
            written.contains("fhir_url = \"http://localhost:3000/fhir/r4\"\nfhir_version = \"r4\""),
            "{written}"
        );
        assert!(!written.contains("r4_url"), "{written}");
    }

    #[test]
    fn a_profile_keeps_the_version_it_names() {
        for release in FHIRRelease::ALL {
            let config: CliConfiguration = toml::from_str(&with_version(release.name())).unwrap();
            assert_eq!(config.profiles[0].fhir_version, *release);

            let written: CliConfiguration =
                toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
            assert_eq!(written.profiles[0].fhir_version, *release);
        }
    }

    #[test]
    fn an_unknown_version_is_named() {
        let error = toml::from_str::<CliConfiguration>(&with_version("r9"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("unknown FHIR version 'r9'"), "{error}");
    }
}
