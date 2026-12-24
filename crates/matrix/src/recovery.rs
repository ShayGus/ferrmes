//! The recovery key of an account, and the signatures that tell other people that this device is real.

use ferrmes_objects::{Error, Result, Val};
use matrix_sdk::{
    encryption::{
        identities::ManualVerifyError,
        secret_storage::{ImportError, SecretStorageError, SecretStore},
    },
    ruma::{events::secret::request::SecretName, serde::Raw},
};
use matrix_sdk_base::crypto::{CrossSigningKeyExport, secret_storage::DecodeError};
use serde_json::Value;

use crate::{
    errors::value,
    machine::{Machine, Opened, failed, refused, sdk_failed},
};

impl Machine {
    /// `verify_with_recovery_key`: takes the keys of the account from the server, and signs this device with them.
    pub(crate) async fn verify(&self, key: &str) -> Result<()> {
        if !self.is_shared() {
            return Err(value(
                "Device keys must be shared before verifying with recovery key",
            ));
        }
        let Opened { sdk, machine, .. } = self.opened()?;
        let secrets = sdk.encryption().secret_storage();
        let secrets = secrets.open_secret_store(key).await;
        let secrets = secrets.map_err(|error| wrong_key(&error))?;
        let keys = CrossSigningKeyExport {
            master_key: Some(secret(&secrets, SecretName::CrossSigningMasterKey).await?),
            user_signing_key: Some(secret(&secrets, SecretName::CrossSigningUserSigningKey).await?),
            self_signing_key: Some(secret(&secrets, SecretName::CrossSigningSelfSigningKey).await?),
        };
        self.find_devices(machine.user_id().to_owned()).await?;
        machine
            .import_cross_signing_keys(keys)
            .await
            .map_err(|error| failed(&error))?;
        let device = sdk.encryption().get_own_device().await;
        let device = device
            .map_err(|error| failed(&error))?
            .ok_or_else(|| failed(&"the server does not know this device"))?;
        device.verify().await.map_err(|error| match error {
            ManualVerifyError::Http(error) => refused(&error),
            error @ ManualVerifyError::Signature(_) => failed(&error),
        })
    }

    /// `get_own_cross_signing_public_keys`: what the server has. `None` when the account has no such keys.
    pub(crate) async fn own_public_keys(&self) -> Result {
        let own = self.opened()?.machine.user_id().to_owned();
        let known = self.find_devices(own.clone()).await?;
        if !known.master_keys.contains_key(&own) {
            return Ok(Val::None);
        }
        Ok([
            ("master_key", first(known.master_keys.get(&own))),
            ("self_signing_key", first(known.self_signing_keys.get(&own))),
            ("user_signing_key", first(known.user_signing_keys.get(&own))),
        ]
        .into_iter()
        .collect())
    }

    /// `generate_recovery_key`: makes new keys for the account, and gives the text that opens them again.
    pub(crate) async fn new_recovery_key(&self) -> Result<String> {
        if !self.is_shared() {
            return Err(value(
                "Device keys must be shared before generating recovery key",
            ));
        }
        let encryption = self.opened()?.sdk.encryption();
        let made = encryption.bootstrap_cross_signing(None).await;
        made.map_err(|error| sdk_failed(&error))?;
        let secrets = encryption.secret_storage().create_secret_store().await;
        let secrets = secrets.map_err(|error| wrong_key(&error))?;
        Ok(secrets.secret_storage_key())
    }
}

async fn secret(secrets: &SecretStore, name: SecretName) -> Result<String> {
    let found = secrets.get_secret(name.clone()).await;
    let found = found.map_err(|error| wrong_key(&error))?;
    found.ok_or_else(|| value(format!("{name} is not encrypted with this key")))
}

/// The first key of a list of keys.
fn first<T>(raw: Option<&Raw<T>>) -> Option<String> {
    let keys: Value = raw?.deserialize_as_unchecked().ok()?;
    let key = keys["keys"].as_object()?.values().next()?.as_str()?;
    Some(key.to_owned())
}

/// The error with the text of the library of Python.
fn wrong_key(error: &SecretStorageError) -> Error {
    match error {
        SecretStorageError::MissingKeyInfo { .. } => value("No default key ID set"),
        SecretStorageError::SecretStorageKey(error) => value(match error {
            DecodeError::Mac(_) => "Key MAC does not match".to_owned(),
            DecodeError::Prefix(..) | DecodeError::Parity(..) | DecodeError::KeyLength(..) => {
                "Invalid recovery key syntax".to_owned()
            }
            error => error.to_string(),
        }),
        SecretStorageError::Sdk(error)
        | SecretStorageError::ImportError {
            error: ImportError::Sdk(error),
            ..
        } => sdk_failed(error),
        error => value(error.to_string()),
    }
}
