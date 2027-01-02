//! What a stand-in for the bridge needs, so that a gateway takes it for the running bridge of its account.

use std::{fs, io, path::PathBuf};

use serde_json::{Map, Value};

use super::{
    bridge,
    session::{DATABASE, FINGERPRINT_FILE, TOKEN_FILE},
    settings::WhatsAppSettings,
};

/// The version that the bridge of this program reports.
pub const VERSION: &str = bridge::SCRIPT_HASH;

/// Makes the files of a linked account whose bridge runs with these settings. Returns the folder of the session.
///
/// # Errors
///
/// The settings are wrong, or a file cannot be written.
pub fn link(
    home: PathBuf,
    extra: &Map<String, Value>,
    variable: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    token: &str,
) -> io::Result<PathBuf> {
    let settings = WhatsAppSettings::read(home, extra, variable)
        .map_err(|error| io::Error::other(error.to_string()))?;
    let session = settings.session_path();
    fs::create_dir_all(session)?;
    fs::write(session.join(DATABASE), "a made-up session")?;
    let account = r#"{"me": {"id": "15550001000:1@s.whatsapp.net"}}"#;
    fs::write(session.join("creds.json"), account)?;
    fs::write(session.join(TOKEN_FILE), token)?;
    fs::write(session.join(FINGERPRINT_FILE), settings.fingerprint()?)?;
    Ok(session.to_owned())
}

/// The answer that proves that the bridge has the token.
#[must_use]
pub fn proof(token: &str, challenge: &[u8]) -> Option<String> {
    bridge::answer(token, challenge)
}
