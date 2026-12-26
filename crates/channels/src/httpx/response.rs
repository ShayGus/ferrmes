use reqwest::header::HeaderMap;

use crate::web_client;

pub(crate) struct Response {
    pub(crate) status: u16,
    pub(crate) reason: String,
    pub(crate) headers: HeaderMap,
    pub(crate) body: Vec<u8>,
    #[cfg(test)]
    pub(super) encoded_body: Vec<u8>,
}

impl Response {
    /// The Python recorder asks for both the decoded text and the parsed value.
    #[cfg(test)]
    pub(super) fn text(&self) -> String {
        use reqwest::header::CONTENT_TYPE;
        let charset = self
            .headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value
                    .split(';')
                    .skip(1)
                    .filter_map(|part| part.split_once('='))
                    .find(|(key, _)| key.trim().eq_ignore_ascii_case("charset"))
            })
            .map_or_else(
                || "utf-8".to_owned(),
                |(_, name)| name.trim().trim_matches(['"', '\'']).to_ascii_lowercase(),
            );
        web_client::charset::decode(&self.body, &charset)
            .unwrap_or_else(|_| String::from_utf8_lossy(&self.body))
            .into_owned()
    }

    /// Python detects the encoding independently of Content-Type. Use the
    /// same substitutions as SMS for values outside the channel JSON types.
    pub(crate) fn json(&self) -> Result<serde_json::Value, String> {
        if let Some(text) = ferrmes_types::decode_json_text(&self.body) {
            return web_client::json::parse(&text.to_string_lossy());
        }
        let text = web_client::charset::decode(&self.body, "utf-8-sig")?;
        web_client::json::parse(&text)
    }

    pub(crate) fn status_error(&self, url: &str) -> String {
        let status = self.status;
        let kind = match status / 100 {
            1 => "Informational response",
            3 => "Redirect response",
            4 => "Client error",
            5 => "Server error",
            _ => "Invalid status code",
        };
        let reason = &self.reason;
        let redirect = self
            .headers
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map_or_else(String::new, |target| {
                format!("Redirect location: '{target}'\n")
            });
        format!(
            "{kind} '{status} {reason}' for url '{url}'\n{redirect}For more information check: https://developer.mozilla.org/en-US/docs/Web/HTTP/Status/{status}"
        )
    }
}
