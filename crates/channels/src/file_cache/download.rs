//! Protected downloads from gateway/platforms/base.py in Hermes v1.0.8.
//! See test-kit/HERMES-LICENSE.

use super::{FileCache, FileKind};
use crate::{
    ChannelSettings, UrlPolicy,
    channel::LOG,
    httpx::{ClientOptions, ErrorKind, HttpClient, Response, SizeLimit, Timeouts},
    url_safety::safe_url_for_log,
};
use reqwest::{
    Url,
    header::{ACCEPT, HeaderMap, HeaderValue, LOCATION, USER_AGENT},
};
#[cfg(test)]
mod tests;

use std::{path::PathBuf, time::Duration};
use tokio::{task::spawn_blocking, time::sleep};
use tracing::debug;

const AGENT: &str = "Mozilla/5.0 (compatible; HermesAgent/1.0)";
const REDIRECTS: u32 = 20;

struct Failure {
    text: String,
    retry: bool,
}
impl From<String> for Failure {
    fn from(text: String) -> Self {
        Self { text, retry: false }
    }
}

impl FileCache {
    #[must_use]
    pub fn with_download_retries(mut self, retries: u32) -> Self {
        self.download_retries = retries;
        self
    }

    /// Use the address policy of this profile for its downloads.
    #[must_use]
    pub fn with_url_policy(mut self, policy: UrlPolicy) -> Self {
        self.urls = policy;
        self
    }
    /// Check all the addresses resolved for a media URL.
    pub async fn is_safe_url(&self, url: &str, settings: &ChannelSettings) -> bool {
        self.urls.permits(url, settings.proxies.as_ref()).await
    }

    /// Download and cache an image from an untrusted URL.
    ///
    /// # Errors
    /// Returns the Hermes error for a refused URL, failed request or cache write.
    pub async fn image_from_url(
        &self,
        url: &str,
        extension: &str,
        settings: &ChannelSettings,
    ) -> Result<PathBuf, String> {
        self.cache_url(url, extension, settings, FileKind::Image, sleep)
            .await
    }

    /// Download and cache audio from an untrusted URL.
    ///
    /// # Errors
    /// Returns the Hermes error for a refused URL, failed request or cache write.
    pub async fn audio_from_url(
        &self,
        url: &str,
        extension: &str,
        settings: &ChannelSettings,
    ) -> Result<PathBuf, String> {
        self.cache_url(url, extension, settings, FileKind::Audio, sleep)
            .await
    }

    fn client(&self, settings: &ChannelSettings) -> Result<HttpClient, String> {
        HttpClient::new(ClientOptions {
            proxies: settings.proxies.clone(),
            url_policy: Some(self.urls.clone()),
            timeouts: Timeouts::all(Duration::from_secs(30)),
            ..ClientOptions::default()
        })
        .map_err(|error| error.text)
    }
    /// Telegram has already checked the URL before trying its own upload.
    pub(crate) async fn download_image(
        &self,
        url: &str,
        settings: &ChannelSettings,
    ) -> Result<Vec<u8>, String> {
        let client = self.client(settings)?;
        let result = self
            .download(&client, url, settings, FileKind::Image, false)
            .await;
        client.close().await;
        result.map_err(|error| error.text)
    }

    async fn cache_url<F: Future<Output = ()>>(
        &self,
        url: &str,
        extension: &str,
        settings: &ChannelSettings,
        kind: FileKind,
        mut wait: impl FnMut(Duration) -> F,
    ) -> Result<PathBuf, String> {
        if !self.is_safe_url(url, settings).await {
            return Err(format!(
                "Blocked unsafe URL (SSRF protection): {}",
                safe_url_for_log(url)
            ));
        }
        let client = self.client(settings)?;
        let retries = self.download_retries;
        let mut attempt = 0;
        let result = loop {
            match self.download(&client, url, settings, kind, true).await {
                Err(failure) if failure.retry && attempt < retries => {
                    attempt += 1;
                    let label = if kind == FileKind::Image {
                        "Media"
                    } else {
                        "Audio"
                    };
                    let delay = Duration::from_millis(1500) * attempt;
                    debug!(target:LOG,"{label} cache retry {attempt}/{retries} for {} ({:.1}s): {}",safe_url_for_log(url),delay.as_secs_f64(),failure.text);
                    wait(delay).await;
                }
                result => break result,
            }
        };
        client.close().await;
        let bytes = result.map_err(|failure| failure.text)?;
        let cache = self.clone();
        let extension = extension.to_owned();
        spawn_blocking(move || {
            if kind == FileKind::Image {
                cache.save_image(&bytes, &extension)
            } else {
                cache.save_audio(&bytes, &extension)
            }
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
    }

    async fn download(
        &self,
        client: &HttpClient,
        address: &str,
        settings: &ChannelSettings,
        kind: FileKind,
        follow: bool,
    ) -> Result<Vec<u8>, Failure> {
        let mut url = Url::parse(address).map_err(|e| e.to_string())?;
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(AGENT));
        if follow {
            headers.insert(
                ACCEPT,
                HeaderValue::from_static(if kind == FileKind::Image {
                    "image/*,*/*;q=0.8"
                } else {
                    "audio/*,*/*;q=0.8"
                }),
            );
        }
        let limit = self.most_bytes.map(|bytes| SizeLimit {
            bytes,
            media: kind.as_str(),
        });
        for _ in 0..=REDIRECTS {
            let response = client
                .download(url.as_str(), headers.clone(), limit)
                .await
                .map_err(|error| Failure {
                    text: error.text,
                    retry: matches!(
                        error.kind,
                        ErrorKind::ReadTimeout
                            | ErrorKind::PoolTimeout
                            | ErrorKind::ConnectTimeout
                            | ErrorKind::WriteTimeout
                    ),
                })?;
            if (200..300).contains(&response.status) {
                return Ok(response.body);
            }
            if (300..400).contains(&response.status)
                && let Some(location) = response
                    .headers
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .filter(|s| !s.is_empty())
            {
                let next = url.join(location).map_err(|e| e.to_string())?;
                if !self.is_safe_url(next.as_str(), settings).await {
                    return Err(format!(
                        "Blocked redirect to private/internal address: {}",
                        safe_url_for_log(next.as_str())
                    )
                    .into());
                }
                if follow && matches!(response.status, 301 | 302 | 303 | 307 | 308) {
                    url = next;
                    continue;
                }
            }
            return Err(status_error(&url, &response));
        }
        Err("Exceeded maximum allowed redirects.".to_owned().into())
    }
}

fn status_error(url: &Url, response: &Response) -> Failure {
    let status = response.status;
    let kind = match status / 100 {
        1 => "Informational response",
        3 => "Redirect response",
        4 => "Client error",
        5 => "Server error",
        _ => "Invalid status code",
    };
    let reason = &response.reason;
    let redirect = response
        .headers
        .get(LOCATION)
        .and_then(|v| v.to_str().ok())
        .map_or_else(String::new, |target| {
            format!("Redirect location: '{target}'\n")
        });
    Failure {
        text: format!(
            "{kind} '{status} {reason}' for url '{url}'\n{redirect}For more information check: https://developer.mozilla.org/en-US/docs/Web/HTTP/Status/{status}"
        ),
        retry: status >= 429,
    }
}
