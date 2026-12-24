//! `mautrix.crypto.attachments`: files for encrypted rooms.

use std::io::{Cursor, Read};

use base64::{
    Engine, alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use matrix_sdk_base::crypto::{AttachmentDecryptor, AttachmentEncryptor, MediaEncryptionInfo};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::Arc;

use crate::machine::{failed, unreadable};

pub(crate) const NAMES: Names = &[
    (
        "mautrix.crypto.attachments:encrypt_attachment",
        Native::Function(|args, _| Box::pin(async move { encrypt(&args) })),
    ),
    (
        "mautrix.crypto.attachments:decrypt_attachment",
        Native::Function(|args, _| Box::pin(async move { decrypt(&args) })),
    ),
];

/// Matrix writes base64 without the `=` at the end, but some programs add it.
const LOOSE: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

fn encrypt(args: &Args) -> Result {
    let bytes = args.need(0, "plaintext")?.bytes().unwrap_or_default();
    let mut source = Cursor::new(bytes);
    let mut work = AttachmentEncryptor::new(&mut source);
    let mut locked = Vec::with_capacity(bytes.len());
    work.read_to_end(&mut locked)
        .map_err(|error| failed(&error))?;
    let about = serde_json::to_value(work.finish()).map_err(|error| failed(&error))?;
    Ok(Val::tuple([locked.into(), Val::object(File(about))]))
}

/// What opens a file again: `EncryptedFile`.
struct File(Value);

impl Object for File {
    fn class(&self) -> &'static str {
        "mautrix.types.event.message:EncryptedFile"
    }

    fn has(&self, name: &str) -> bool {
        name == "serialize"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "serialize" => Ok(Val::from_json(self.0.clone())),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

fn decrypt(args: &Args) -> Result {
    let bytes = args.need(0, "ciphertext")?.bytes().unwrap_or_default();
    let part = |place, name| {
        let text = args.get(place, name).and_then(Val::text);
        text.and_then(|text| LOOSE.decode(text).ok())
    };
    if part(2, "hash").as_deref() != Some(&*Sha256::digest(bytes)) {
        return Err(unreadable("Mismatched SHA-256 digest"));
    }
    let key = part(1, "key").ok_or_else(|| unreadable("Error decoding key"))?;
    let start = part(3, "iv").ok_or_else(|| unreadable("Error decoding IV"))?;
    if start.len() != 16 {
        return Err(unreadable("Invalid IV length"));
    }
    if key.len() != 32 {
        return Err(unreadable("Failed to create AES cipher"));
    }
    let url_safe = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let about = json!({
        "v": "v2",
        "key": {
            "kty": "oct",
            "key_ops": ["encrypt", "decrypt"],
            "alg": "A256CTR",
            "k": url_safe.encode(key),
            "ext": true,
        },
        "iv": LOOSE.encode(start),
        "hashes": {"sha256": LOOSE.encode(Sha256::digest(bytes))},
    });
    let about: MediaEncryptionInfo =
        serde_json::from_value(about).map_err(|error| unreadable(&error.to_string()))?;
    let mut source = Cursor::new(bytes);
    let work = AttachmentDecryptor::new(&mut source, about);
    let mut work = work.map_err(|error| unreadable(&error.to_string()))?;
    let mut open = Vec::with_capacity(bytes.len());
    work.read_to_end(&mut open)
        .map_err(|error| unreadable(&error.to_string()))?;
    Ok(open.into())
}
