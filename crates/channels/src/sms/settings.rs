use crate::{
    ConnectError,
    python::{parse_int, strip},
};

/// What the owner set for SMS.
#[derive(Clone)]
pub struct SmsSettings {
    pub(super) account_sid: String,
    pub(super) auth_token: String,
    /// The number that sends the answers.
    pub(super) phone_number: String,
    pub(super) host: String,
    /// The port of the web hook. A number that is no port stops the channel only when it connects.
    pub(super) port: String,
    /// The address of the web hook as Twilio knows it. Without it, nobody can check a signature.
    pub(super) web_hook_url: String,
    pub(super) allows_no_signature: bool,
    /// The numbers that belong to other bots.
    pub(super) bots: Vec<String>,
}

/// `SMS_WEBHOOK_PORT` is not a number. The text is the one of Python.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PortError(String);

impl SmsSettings {
    /// Reads the variables of the profile that the channel belongs to. `bots` is `bot_users` from `config.yaml`.
    ///
    /// The channel keeps these settings across reconnects. To apply changes, read them again and create a new channel.
    ///
    /// # Errors
    ///
    /// If the port is not a number.
    pub fn read(
        variable: impl Fn(&str) -> Option<String>,
        bots: impl IntoIterator<Item = String>,
    ) -> Result<Self, PortError> {
        let text = |name| variable(name).unwrap_or_default();
        let port = variable("SMS_WEBHOOK_PORT")
            .map_or_else(|| Ok("8080".to_owned()), |port| parse_int(&port));
        Ok(Self {
            account_sid: text("TWILIO_ACCOUNT_SID"),
            // A token of spaces is no token.
            auth_token: strip(&text("TWILIO_AUTH_TOKEN")).to_owned(),
            phone_number: text("TWILIO_PHONE_NUMBER"),
            host: variable("SMS_WEBHOOK_HOST").unwrap_or_else(|| "127.0.0.1".to_owned()),
            port: port.map_err(PortError)?,
            web_hook_url: strip(&text("SMS_WEBHOOK_URL")).to_owned(),
            allows_no_signature: text("SMS_INSECURE_NO_SIGNATURE").to_lowercase() == "true",
            bots: bots.into_iter().map(|bot| strip(&bot).to_owned()).collect(),
        })
    }

    /// Says if the channel can start with these settings.
    pub(super) fn check(&self) -> Result<(), ConnectError> {
        let (code, text) = if self.phone_number.is_empty() {
            (
                "sms_missing_phone_number",
                "[sms] TWILIO_PHONE_NUMBER not set — cannot send replies",
            )
        } else if self.web_hook_url.is_empty() && !self.allows_no_signature {
            (
                "sms_missing_webhook_url",
                "[sms] Refusing to start: SMS_WEBHOOK_URL is required for Twilio signature validation. Set it to the \
                 public URL configured in your Twilio console (e.g. https://example.com/webhooks/twilio). For local \
                 development without validation, set SMS_INSECURE_NO_SIGNATURE=true (NOT recommended for production).",
            )
        } else {
            return Ok(());
        };
        Err(ConnectError::Fatal {
            code,
            text: text.to_owned(),
            is_retryable: false,
        })
    }
}
