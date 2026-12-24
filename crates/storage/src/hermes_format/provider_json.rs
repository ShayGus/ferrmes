use std::borrow::Cow;

use ferrmes_types::{Json, ProviderJson};

use crate::StoreError;

/// The text for a cell. Python-falsy values leave the cell empty, and a string is its own text.
pub(crate) fn provider_json_to_text(
    json: &ProviderJson,
) -> Result<Option<Cow<'_, str>>, StoreError> {
    let text = match json {
        ProviderJson::Text(text) => Cow::Borrowed(text.as_str()),
        ProviderJson::Value(json) if is_falsy(json) => return Ok(None),
        ProviderJson::Value(json) => {
            match json.to_text().map(ferrmes_types::Wtf8Buf::into_string) {
                None => Cow::Borrowed(json.as_str()),
                Some(Ok(text)) => Cow::Owned(text),
                Some(Err(_)) => return Err(StoreError::HalfCharacter),
            }
        }
    };
    Ok(Some(text).filter(|text| !text.is_empty()))
}

/// `not value`: Python counts zero and `False` as empty too.
fn is_falsy(value: &Json) -> bool {
    matches!(
        value.as_str(),
        "null" | "false" | "0" | "0.0" | "-0.0" | r#""""# | "[]" | "{}"
    )
}
