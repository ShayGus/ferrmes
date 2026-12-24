//! The recovery key of an account, and the signatures that tell other people that this device is real.

use ferrmes_objects::{Result, Val, World};
use matrix_sdk_crypto::{
    CrossSigningKeyExport,
    secret_storage::{AesHmacSha2EncryptedData, DecodeError, SecretStorageKey},
    types::requests::AnyIncomingResponse,
};
use ruma::{
    TransactionId,
    api::client::keys::upload_signing_keys,
    events::{
        EventContentFromType, secret::request::SecretName,
        secret_storage::key::SecretStorageKeyEventContent,
    },
};
use serde_json::{Value, json, value::to_raw_value};

use crate::{
    errors::{NOT_FOUND, value},
    machine::{Machine, failed},
};

const DEFAULT_KEY: &str = "m.secret_storage.default_key";

const MASTER: SecretName = SecretName::CrossSigningMasterKey;
const USERS: SecretName = SecretName::CrossSigningUserSigningKey;
const DEVICES: SecretName = SecretName::CrossSigningSelfSigningKey;

impl Machine {
    /// `verify_with_recovery_key`: takes the keys of the account from the server, and signs this device with them.
    pub(crate) async fn verify(&self, key: &str, world: &World) -> Result<()> {
        if !self.is_shared() {
            return Err(value(
                "Device keys must be shared before verifying with recovery key",
            ));
        }
        let name = match self.client.account_data(DEFAULT_KEY, world).await {
            Ok(data) => data["key"].as_str().unwrap_or_default().to_owned(),
            Err(error) if world.comes_from(error.class(), NOT_FOUND) => String::new(),
            Err(error) => return Err(error),
        };
        if name.is_empty() {
            return Err(value("No default key ID set"));
        }
        let event = format!("m.secret_storage.key.{name}");
        let data = self.client.account_data(&event, world).await?;
        let data = to_raw_value(&data).map_err(|error| failed(&error))?;
        let data = SecretStorageKeyEventContent::from_parts(&event, &data);
        let data = data.map_err(|error| value(error.to_string()))?;
        let key = SecretStorageKey::from_account_data(key, data).map_err(|error| {
            value(match error {
                DecodeError::Mac(_) => "Key MAC does not match".to_owned(),
                DecodeError::Base58(error) => error.to_string(),
                DecodeError::Prefix(..) | DecodeError::Parity(..) | DecodeError::KeyLength(..) => {
                    "Invalid recovery key syntax".to_owned()
                }
                error => error.to_string(),
            })
        })?;
        let keys = CrossSigningKeyExport {
            master_key: Some(self.secret(&key, &MASTER, world).await?),
            user_signing_key: Some(self.secret(&key, &USERS, world).await?),
            self_signing_key: Some(self.secret(&key, &DEVICES, world).await?),
        };
        let machine = self.machine()?;
        let own = machine.user_id().to_owned();
        self.find_devices(&machine, own.clone(), world).await?;
        machine
            .import_cross_signing_keys(keys)
            .await
            .map_err(|error| failed(&error))?;
        let device = machine
            .get_device(&own, machine.device_id(), None)
            .await
            .map_err(|error| failed(&error))?
            .ok_or_else(|| failed(&"the server does not know this device"))?;
        let signature = device.verify().await.map_err(|error| failed(&error))?;
        self.upload_signatures(signature, world).await
    }

    async fn secret(
        &self,
        key: &SecretStorageKey,
        name: &SecretName,
        world: &World,
    ) -> Result<String> {
        let data = self.client.account_data(name.as_str(), world).await?;
        let locked = &data["encrypted"][key.key_id()];
        let locked: AesHmacSha2EncryptedData = serde_json::from_value(locked.clone())
            .map_err(|_| value(format!("{name} is not encrypted with key {}", key.key_id())))?;
        let open = key
            .decrypt(&locked, name)
            .map_err(|_| value("Invalid MAC"))?;
        String::from_utf8(open).map_err(|error| value(error.to_string()))
    }

    /// `get_own_cross_signing_public_keys`: what the server has. `None` when the account has no such keys.
    pub(crate) async fn own_public_keys(&self, world: &World) -> Result {
        let machine = self.machine()?;
        let own = machine.user_id().to_owned();
        let known = self.find_devices(&machine, own.clone(), world).await?;
        let Some(master) = known.master_keys.get(&own) else {
            return Ok(Val::None);
        };
        let first = |raw: Option<Value>| {
            let keys = raw?;
            let key = keys["keys"].as_object()?.values().next()?.as_str()?;
            Some(key.to_owned())
        };
        let read = |keys: &ruma::serde::Raw<_>| keys.deserialize_as_unchecked().ok();
        let other = |keys: Option<&ruma::serde::Raw<_>>| {
            keys.and_then(|keys| keys.deserialize_as_unchecked().ok())
        };
        Ok([
            ("master_key", first(read(master))),
            (
                "self_signing_key",
                first(other(known.self_signing_keys.get(&own))),
            ),
            (
                "user_signing_key",
                first(other(known.user_signing_keys.get(&own))),
            ),
        ]
        .into_iter()
        .collect())
    }

    /// `generate_recovery_key`: makes new keys for the account, and gives the text that opens them again.
    pub(crate) async fn new_recovery_key(&self, world: &World) -> Result<String> {
        if !self.is_shared() {
            return Err(value(
                "Device keys must be shared before generating recovery key",
            ));
        }
        let machine = self.machine()?;
        let requests = machine
            .bootstrap_cross_signing(true)
            .await
            .map_err(|error| failed(&error))?;
        let keys = machine
            .export_cross_signing_keys()
            .await
            .map_err(|error| failed(&error))?
            .ok_or_else(|| failed(&"the new keys are not there"))?;
        let key = SecretStorageKey::new();
        let about = serde_json::to_value(key.event_content()).map_err(|error| failed(&error))?;
        let event = key.event_type().to_string();
        self.client.set_account_data(&event, about, world).await?;
        for (name, seed) in [
            (MASTER, &keys.master_key),
            (USERS, &keys.user_signing_key),
            (DEVICES, &keys.self_signing_key),
        ] {
            let seed = seed
                .as_deref()
                .ok_or_else(|| failed(&"a new key is not there"))?;
            let locked = key.encrypt(seed.as_bytes().to_vec(), &name);
            let data = json!({"encrypted": {key.key_id(): locked}});
            self.client
                .set_account_data(name.as_str(), data, world)
                .await?;
        }
        let public = upload_signing_keys::v3::Request::from(&requests.upload_signing_keys_req);
        let answer = self.client.api.exchange(world, public).await?;
        machine
            .mark_request_as_sent(
                &TransactionId::new(),
                AnyIncomingResponse::SigningKeysUpload(&answer),
            )
            .await
            .map_err(|error| failed(&error))?;
        let default = json!({"key": key.key_id()});
        self.client
            .set_account_data(DEFAULT_KEY, default, world)
            .await?;
        self.upload_signatures(requests.upload_signatures_req, world)
            .await?;
        Ok(spaced(&key.to_base58()))
    }
}

/// The text of a key in groups of four characters.
fn spaced(key: &str) -> String {
    let letters: Vec<_> = key.chars().filter(|letter| *letter != ' ').collect();
    let groups: Vec<String> = letters
        .chunks(4)
        .map(|group| group.iter().collect())
        .collect();
    groups.join(" ")
}
