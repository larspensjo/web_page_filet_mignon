//! A made-up key and default download settings for the Brave tests.

use harvester_engine::FetchSettings;

use crate::credentials::ApiKey;

pub(super) fn synthetic_key(value: &str) -> ApiKey {
    ApiKey::from_trusted(value.to_owned())
}

pub(super) fn default_settings() -> FetchSettings {
    FetchSettings::default()
}
