use crate::config::ServerConfig;
use haste_fhir_model::shared::generated::resources::ClientApplication;

pub mod admin_app;

#[allow(dead_code)]
pub fn get_hardcoded_clients(config: &ServerConfig) -> Vec<ClientApplication> {
    let mut hardcoded_apps = vec![];

    if let Some(app) = admin_app::get_admin_app(config) {
        hardcoded_apps.push(app);
    }

    hardcoded_apps
}
