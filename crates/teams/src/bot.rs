//! What the bot sends to its chats.

use std::env;

use ferrmes_net::client::Client;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;

use crate::{
    cloud::Cloud,
    login::Login,
    web::{self, Problem},
};

/// The number of a message when Microsoft gives none, for example for the sign that the bot writes.
const NO_NUMBER: &str = "DO_NOT_USE_PLACEHOLDER_ID";
/// `quote(text, safe='')` of Python.
const PART: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~');

/// A bot with its connection to Microsoft.
pub struct Bot {
    pub login: Login,
    pub cloud: &'static Cloud,
    /// The server for a chat that did not name its own.
    pub service: String,
    agent: String,
    web: Client,
}

impl Bot {
    /// `agent` is the name of the program that uses the bot.
    pub fn new(id: &str, secret: &str, tenant: &str, agent: &str) -> Result<Self, Problem> {
        let known = |name| env::var(name).ok().filter(|value| !value.is_empty());
        let cloud = Cloud::named(&known("CLOUD").unwrap_or_default()).map_err(Problem::Request)?;
        let service = known("SERVICE_URL");
        let service = service
            .as_deref()
            .unwrap_or("https://smba.trafficmanager.net/teams");
        let agent = format!("{agent} teams.py[apps]/2.3.0");
        Ok(Self {
            login: Login::new(id, secret, tenant, cloud)?,
            cloud,
            service: service.trim_end_matches('/').to_owned(),
            agent: agent.trim_start().to_owned(),
            web: web::client(None),
        })
    }

    /// Sends a message, and gives its number. `service` is the server of the chat. With `under`, the message is an answer
    /// below that one. A message that has a number replaces the one with this number.
    pub async fn send(
        &self,
        service: &str,
        chat: &str,
        under: Option<&str>,
        message: &Value,
    ) -> Result<String, Problem> {
        let start = format!("{}/v3/conversations", service.trim_end_matches('/'));
        let known = message["id"].as_str().filter(|id| !id.is_empty());
        let request = match (known, under) {
            (Some(id), _) => self.web.request(
                "PUT".parse().map_err(|_| wrong("PUT"))?,
                &format!("{start}/{chat}/activities/{id}"),
            ),
            (None, None) => self.web.post(&format!("{start}/{chat}/activities")),
            (None, Some(under)) => {
                for (name, part) in [("conversation_id", chat), ("activity_id", under)] {
                    if part == "." || part == ".." {
                        return Err(wrong(&format!("{name} must not be a dot segment")));
                    }
                }
                let part = |text| utf8_percent_encode(text, PART);
                self.web.post(&format!(
                    "{start}/{}/replyChains/{}",
                    part(chat),
                    part(under)
                ))
            }
        };
        let key = self.login.key().await?;
        let request = request
            .header("User-Agent", &self.agent)
            .header("Authorization", &format!("Bearer {key}"));
        let mut reply = web::good(request.json(message).send().await?)?;
        let text = reply.text().await?;
        let given = match serde_json::from_str(&text) {
            Ok(given @ Value::Object(_)) => given,
            // Microsoft sends nothing back for the sign that the bot writes.
            Err(error) if error.column() <= 1 => Value::Null,
            Ok(_) | Err(_) => return Err(wrong("the answer of Microsoft is no table")),
        };
        let id = &given["id"];
        Ok(id.as_str().unwrap_or(NO_NUMBER).to_owned())
    }
}

fn wrong(text: &str) -> Problem {
    Problem::Request(text.to_owned())
}
