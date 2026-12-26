use std::time::Duration;

use base64::{Engine as _, prelude::BASE64_STANDARD};
use reqwest::{Url, header::HeaderValue};
use serde_json::Value;
use tracing::error;

use super::{LOG, SmsSettings};
use crate::{SendError, SendResult, Sent, python, send::hide_phone, web_client::WebClient};

/// Sends messages with the REST API of Twilio.
pub(super) struct Twilio {
    /// The address of all accounts.
    pub(super) accounts_url: String,
    /// The time for one message with its answer.
    pub(super) timeout: Duration,
    account_sid: String,
    auth_token: String,
    phone_number: String,
}

impl Twilio {
    pub(super) fn new(settings: &SmsSettings) -> Self {
        Self {
            accounts_url: "https://api.twilio.com/2010-04-01/Accounts".to_owned(),
            timeout: Duration::from_secs(30),
            account_sid: settings.account_sid.clone(),
            auth_token: settings.auth_token.clone(),
            phone_number: settings.phone_number.clone(),
        }
    }

    /// Sends one message. The text must not be longer than Twilio allows.
    pub(super) async fn send(&self, client: &WebClient, to: &str, text: &str) -> SendResult {
        let user = format!("{}:{}", self.account_sid, self.auth_token);
        if let Some(error) = python::ascii_error(&user) {
            return Err(SendError {
                is_final: true,
                ..SendError::new(error)
            });
        }
        let answer = match self.post(client, &user, to, text).await {
            Ok(answer) => answer,
            Err(error) => {
                error!(target: LOG, "[sms] send error to {}: {error}", hide_phone(to));
                return Err(SendError::new(error));
            }
        };
        match answer {
            Answer::Taken(message_id) => Ok(Sent {
                message_id,
                ..Sent::default()
            }),
            Answer::Refused { status, reason } => {
                error!(target: LOG, "[sms] send failed to {}: {status} {reason}", hide_phone(to));
                Err(SendError::new(format!("Twilio {status}: {reason}")))
            }
        }
    }

    async fn post(
        &self,
        client: &WebClient,
        user: &str,
        to: &str,
        text: &str,
    ) -> Result<Answer, String> {
        let url = format!("{}/{}/Messages.json", self.accounts_url, self.account_sid);
        let url = Url::parse(&url).map_err(|error| error.to_string())?;
        let login = format!("Basic {}", BASE64_STANDARD.encode(user));
        let mut authorization = HeaderValue::try_from(login).map_err(|error| error.to_string())?;
        authorization.set_sensitive(true);
        let form = [
            ("From", self.phone_number.as_str()),
            ("To", to),
            ("Body", text),
        ];
        let answer = client.post_form(url, authorization, &form).await?;
        Answer::new(answer.status, &answer.json()?)
    }
}

enum Answer {
    /// Twilio sends the message. It has this id.
    Taken(Option<String>),
    Refused {
        status: u16,
        reason: String,
    },
}

impl Answer {
    fn new(status: u16, answer: &Value) -> Result<Self, String> {
        let Value::Object(fields) = answer else {
            // The error of Python for `answer.get(…)`.
            let kind = python::json_type(answer);
            return Err(format!("'{kind}' object has no attribute 'get'"));
        };
        if status >= 400 {
            let reason = python::json_str(fields.get("message").unwrap_or(answer));
            return Ok(Self::Refused { status, reason });
        }
        Ok(Self::Taken(match fields.get("sid") {
            None => Some(String::new()),
            Some(Value::Null) => None,
            Some(id) => Some(python::json_str(id)),
        }))
    }
}
