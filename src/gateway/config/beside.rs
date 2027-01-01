//! The model server for a question beside the turns of a chat, such as the one for its title.
//!
//! Hermes: `_resolve_named_custom_branch` and `_resolve_custom_branch` in `agent/auxiliary_client.py` (MIT, see
//! test-kit/HERMES-LICENSE).

use reqwest::Url;

use super::{
    Config, Extras, NO_KEY, Route, RouteError, chat_completions, is_key, unnamed::is_same_text,
};
use crate::gateway::servers::{self, Server};

/// What the settings of a task say about its server.
pub(in crate::gateway) struct OwnServer {
    /// As the person wrote it.
    pub(in crate::gateway) provider: String,
    pub(in crate::gateway) base_url: Option<String>,
    pub(in crate::gateway) key: Option<String>,
}

impl Config {
    /// The server for a question of `chat`. `None`: the settings have no server with this name.
    pub(in crate::gateway) fn route_beside(
        &self,
        chat: &Route,
        own: OwnServer,
    ) -> Result<Option<Route>, RouteError> {
        let OwnServer {
            provider,
            base_url,
            key,
        } = own;
        let name = provider.to_lowercase();
        let name = name.strip_prefix("custom:").unwrap_or(&name).trim();
        let is_program = is_program(name);
        let is_unnamed = is_program || ["", "custom", "local", "main"].contains(&name);
        let named = servers::find(&self.file, || self.servers(), name);
        let route = match (named, base_url) {
            (Some(server), base_url) => self.at_named(chat, &server, base_url, key)?,
            (None, Some(address)) if is_unnamed => {
                self.at_address(chat, address, key, is_program)?
            }
            (None, None) if is_unnamed => chat.clone(),
            (None, _) => return Ok(None),
        };
        Ok(Some(Route { provider, ..route }))
    }

    /// The settings of the task go before those of the server.
    fn at_named(
        &self,
        chat: &Route,
        server: &Server,
        base_url: Option<String>,
        key: Option<String>,
    ) -> Result<Route, RouteError> {
        let secret = &server.secret;
        if key.is_none() && secret.is_from_a_command {
            return Err(RouteError::KeyCommand(server.name.clone()));
        }
        if let Some(mode) = &server.api_mode
            && mode != "chat_completions"
        {
            return Err(RouteError::ApiMode(mode.clone()));
        }
        let of_server = || {
            let text = secret.text.clone();
            let of_variable = || self.env.get(secret.variable.as_deref()?);
            let usable = text.clone().filter(|key| is_key(key));
            usable.or_else(of_variable).or(text)
        };
        let key = key.or_else(of_server).unwrap_or_else(|| {
            tracing::warn!(
                target: "agent.auxiliary_client",
                "resolve_provider_client: named custom provider {} has no resolvable api_key — request will be sent \
                 with placeholder {NO_KEY} and will 401 on auth-required endpoints",
                ferrmes_types::str_repr(&*server.name),
            );
            NO_KEY.to_owned()
        });
        let base_url = base_url.unwrap_or_else(|| server.base_url.clone());
        let mut route = at(chat, base_url, key)?;
        route.extras.headers = Extras::headers_of(server)?;
        Ok(route)
    }

    fn at_address(
        &self,
        chat: &Route,
        mut base_url: String,
        key: Option<String>,
        is_program: bool,
    ) -> Result<Route, RouteError> {
        let url = chat_completions(&base_url);
        let url = url.ok_or_else(|| RouteError::BaseUrl(base_url.clone()))?;
        let has_path = Url::parse(&base_url).is_ok_and(|url| url.path() != "/");
        if is_program && !has_path {
            base_url = format!("{}/v1", base_url.trim_end_matches('/'));
        }
        let key = match key {
            Some(key) => key,
            None if is_program => NO_KEY.to_owned(),
            None if url.origin() == chat.url.origin() => chat.key.secret().to_owned(),
            None => self.key_at(&base_url).secret().to_owned(),
        };
        let is_of_chat = is_same_text(&base_url, &chat.base_url) && key == chat.key.secret();
        let headers = if is_of_chat {
            chat.extras.headers.clone()
        } else {
            self.headers_for("custom", &base_url, &key)?
        };
        let mut route = at(chat, base_url, key)?;
        route.extras.headers = headers;
        Ok(route)
    }
}

/// The name of a program for a server of the person. Such a server never gets a key that is for another one.
pub(in crate::gateway) fn is_program(name: &str) -> bool {
    ["ollama", "vllm", "llamacpp", "llama.cpp", "llama-cpp"]
        .iter()
        .any(|program| name.eq_ignore_ascii_case(program))
}

fn at(chat: &Route, base_url: String, key: String) -> Result<Route, RouteError> {
    let route = chat.clone().at(&base_url, key);
    route.ok_or(RouteError::BaseUrl(base_url))
}
