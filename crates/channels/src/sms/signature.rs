//! The signature that Twilio puts on each message.
//!
//! See <https://www.twilio.com/docs/usage/security#validating-requests>.

use base64::{Engine as _, prelude::BASE64_STANDARD};
use hmac::{Hmac, KeyInit as _, Mac as _};
use indexmap::IndexMap;
use sha1::Sha1;

use crate::url::{SplitUrl, UrlError};

/// Says if Twilio signed this form for this address. The address can be with or without its usual port.
pub(super) fn is_valid(
    token: &str,
    url: &str,
    form: &IndexMap<String, Vec<String>>,
    signature: &[u8],
) -> Result<bool, UrlError> {
    // Everybody knows an empty key.
    let fits = |url: &str| !token.is_empty() && has_signed(token, url, form, signature);
    Ok(fits(url) || with_other_port(url)?.is_some_and(|url| fits(&url)))
}

fn has_signed(
    token: &str,
    url: &str,
    form: &IndexMap<String, Vec<String>>,
    signature: &[u8],
) -> bool {
    let (Ok(mut mac), Ok(signature)) = (
        Hmac::<Sha1>::new_from_slice(token.as_bytes()),
        BASE64_STANDARD.decode(signature),
    ) else {
        return false;
    };
    mac.update(url.as_bytes());
    let mut fields: Vec<_> = form.iter().collect();
    fields.sort_unstable_by_key(|(name, _)| *name);
    for (name, values) in fields {
        mac.update(name.as_bytes());
        mac.update(values.first().map_or(&[], String::as_bytes));
    }
    mac.verify_slice(&signature).is_ok()
}

/// Adds the usual port to an address, or removes it. An address with another port stays as it is.
///
/// Python writes the address in its own way, for example without the user.
fn with_other_port(url: &str) -> Result<Option<String>, UrlError> {
    let url = SplitUrl::new(url)?;
    let usual_port = match url.scheme.as_str() {
        "https" => 443,
        "http" => 80,
        _ => return Ok(None),
    };
    let host = url.host();
    let host = match url.port()? {
        Some(port) if port == usual_port => host.unwrap_or_default(),
        Some(_) => return Ok(None),
        None => format!("{}:{usual_port}", host.as_deref().unwrap_or("None")),
    };
    // Python drops the mark of empty parameters. They are in the last part of the path.
    let file = url.path.rfind('/').map_or(0, |mark| mark + 1);
    let path = match url.path[file..].split_once(';') {
        Some((_, "")) => &url.path[..url.path.len() - 1],
        _ => &url.path,
    };
    let part = |mark: &str, text: &str| {
        if text.is_empty() {
            String::new()
        } else {
            format!("{mark}{text}")
        }
    };
    Ok(Some(format!(
        "{}://{host}{path}{}{}",
        url.scheme,
        part("?", &url.query),
        part("#", &url.fragment),
    )))
}
