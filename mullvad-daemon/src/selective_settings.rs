use mullvad_types::relay_list::RelayList;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};
use tokio::io::AsyncWriteExt;

const SCHEMA_VERSION: u32 = 1;
const DEFAULT_ROTATION_INTERVAL_SECONDS: u64 = 24 * 60 * 60;
// The desktop Protobuf bindings represent the interval as a JavaScript number.
const MAX_ROTATION_INTERVAL_SECONDS: u64 = u32::MAX as u64;

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RelayId {
    pub country_code: String,
    pub city_code: String,
    pub hostname: String,
}

impl From<mullvad_management_interface::types::SelectiveRelayId> for RelayId {
    fn from(value: mullvad_management_interface::types::SelectiveRelayId) -> Self {
        Self {
            country_code: value.country_code,
            city_code: value.city_code,
            hostname: value.hostname,
        }
    }
}

impl From<RelayId> for mullvad_management_interface::types::SelectiveRelayId {
    fn from(value: RelayId) -> Self {
        Self {
            country_code: value.country_code,
            city_code: value.city_code,
            hostname: value.hostname,
        }
    }
}

impl From<SelectiveSettings> for mullvad_management_interface::types::SelectiveSettings {
    fn from(value: SelectiveSettings) -> Self {
        Self {
            schema_version: value.schema_version,
            preferred_relays: value.preferred_relays.into_iter().map(Into::into).collect(),
            rotation_interval_seconds: value.rotation_interval_seconds,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SelectiveSettings {
    pub schema_version: u32,
    pub preferred_relays: Vec<RelayId>,
    pub rotation_interval_seconds: u64,
}

impl Default for SelectiveSettings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            preferred_relays: Vec::new(),
            rotation_interval_seconds: DEFAULT_ROTATION_INTERVAL_SECONDS,
        }
    }
}

#[derive(Debug)]
pub enum Update {
    AddRelay(RelayId),
    RemoveRelay(RelayId),
    SetRotationInterval(u64),
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Failed to read selective settings")]
    Read(#[source] std::io::Error),
    #[error("Failed to parse selective settings")]
    Parse(#[source] serde_json::Error),
    #[error("Invalid selective settings: {0}")]
    Invalid(&'static str),
    #[error("Failed to serialize selective settings")]
    Serialize(#[source] serde_json::Error),
    #[error("Failed to save selective settings")]
    Write(#[source] std::io::Error),
}

impl From<Error> for mullvad_management_interface::Status {
    fn from(error: Error) -> Self {
        match error {
            Error::Invalid(_) => Self::invalid_argument(error.to_string()),
            _ => Self::failed_precondition(error.to_string()),
        }
    }
}

impl SelectiveSettings {
    fn validate(&self) -> Result<(), Error> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(Error::Invalid("unsupported schema version"));
        }
        if !(1..=MAX_ROTATION_INTERVAL_SECONDS).contains(&self.rotation_interval_seconds) {
            return Err(Error::Invalid(
                "rotation interval must be between 1 and 4294967295 seconds",
            ));
        }
        let mut relays = BTreeSet::new();
        for relay in &self.preferred_relays {
            if relay.country_code.is_empty()
                || relay.city_code.is_empty()
                || relay.hostname.is_empty()
            {
                return Err(Error::Invalid("relay identity fields must not be empty"));
            }
            if !relays.insert(relay) {
                return Err(Error::Invalid("duplicate preferred relay"));
            }
        }
        Ok(())
    }
}

pub async fn load(path: &Path) -> Result<SelectiveSettings, Error> {
    let bytes = match tokio::fs::read(path).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(SelectiveSettings::default());
        }
        Err(error) => return Err(Error::Read(error)),
    };
    let settings: SelectiveSettings = serde_json::from_slice(&bytes).map_err(Error::Parse)?;
    settings.validate()?;
    Ok(settings)
}

pub async fn update(path: &Path, change: Update, inventory: &RelayList) -> Result<(), Error> {
    let mut settings = load(path).await?;
    match change {
        Update::AddRelay(relay) => {
            let count = inventory
                .countries
                .iter()
                .filter(|country| country.code == relay.country_code)
                .flat_map(|country| &country.cities)
                .filter(|city| city.code == relay.city_code)
                .flat_map(|city| &city.relays)
                .filter(|item| item.hostname == relay.hostname)
                .count();
            if count != 1 {
                return Err(Error::Invalid(
                    "relay identity does not uniquely match current inventory",
                ));
            }
            if !settings.preferred_relays.contains(&relay) {
                settings.preferred_relays.push(relay);
            }
        }
        Update::RemoveRelay(relay) => settings.preferred_relays.retain(|item| item != &relay),
        Update::SetRotationInterval(seconds) => settings.rotation_interval_seconds = seconds,
    }
    settings.validate()?;
    let bytes = serde_json::to_vec_pretty(&settings).map_err(Error::Serialize)?;
    let mut file = mullvad_fs::AtomicFile::new(path)
        .await
        .map_err(Error::Write)?;
    file.write_all(&bytes).await.map_err(Error::Write)?;
    file.finalize().await.map_err(Error::Write)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn missing_file_defaults_and_updates_persist() {
        let dir = std::env::temp_dir().join(format!(
            "mullvad-selective-settings-{}",
            rand::random::<u64>()
        ));
        tokio::fs::create_dir(&dir).await.unwrap();
        let path = dir.join("settings.json");
        let settings = load(&path).await.unwrap();
        assert!(settings.preferred_relays.is_empty());
        assert_eq!(settings.rotation_interval_seconds, 86_400);
        update(
            &path,
            Update::SetRotationInterval(3600),
            &RelayList::empty(),
        )
        .await
        .unwrap();
        assert_eq!(load(&path).await.unwrap().rotation_interval_seconds, 3600);
        assert!(
            update(&path, Update::SetRotationInterval(0), &RelayList::empty())
                .await
                .is_err()
        );
        assert!(
            update(
                &path,
                Update::SetRotationInterval(MAX_ROTATION_INTERVAL_SECONDS + 1),
                &RelayList::empty()
            )
            .await
            .is_err()
        );
        assert_eq!(load(&path).await.unwrap().rotation_interval_seconds, 3600);
        tokio::fs::remove_dir_all(dir).await.unwrap();
    }

    #[tokio::test]
    async fn malformed_or_future_settings_are_never_overwritten() {
        let dir = std::env::temp_dir().join(format!(
            "mullvad-selective-settings-{}",
            rand::random::<u64>()
        ));
        tokio::fs::create_dir(&dir).await.unwrap();
        let path = dir.join("settings.json");
        for bytes in [
            b"{broken".as_slice(),
            br#"{"schema_version":2,"preferred_relays":[],"rotation_interval_seconds":86400}"#
                .as_slice(),
        ] {
            tokio::fs::write(&path, bytes).await.unwrap();
            assert!(
                update(
                    &path,
                    Update::SetRotationInterval(3600),
                    &RelayList::empty()
                )
                .await
                .is_err()
            );
            assert_eq!(tokio::fs::read(&path).await.unwrap(), bytes);
        }
        tokio::fs::remove_dir_all(dir).await.unwrap();
    }

    #[tokio::test]
    async fn unknown_relay_cannot_be_added() {
        let path = std::env::temp_dir().join(format!(
            "mullvad-selective-settings-{}",
            rand::random::<u64>()
        ));
        let relay = RelayId {
            country_code: "se".into(),
            city_code: "got".into(),
            hostname: "example".into(),
        };
        assert!(
            update(&path, Update::AddRelay(relay), &RelayList::empty())
                .await
                .is_err()
        );
        assert!(!path.exists());
    }
}
