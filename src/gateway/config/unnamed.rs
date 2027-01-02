//! The model server of the `model` section, which has no name of its own: its address, its key and its headers.
//!
//! The rules and the texts of the log are from `hermes_cli/runtime_provider_backends.py`,
//! `hermes_cli/runtime_provider_custom.py` and `agent/custom_entry_pool.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use reqwest::{Url, header::HeaderMap};

use super::{
    ApiKey, Config, Extras, NO_KEY, Place, RouteError, chat_completions, filled, is_host, is_key,
    is_loopback, is_word_for_custom, key_for,
};
use crate::gateway::servers::{self, Secret, Server};

const LOG: &str = "hermes_cli.runtime_provider";

/// An address of the `model` section or of the variable for it.
struct Address<'c> {
    text: &'c str,
    url: Url,
    /// It is `model.base_url`, so the key of the section can go there.
    is_of_settings: bool,
    /// The route is the one of `provider: custom`.
    is_custom: bool,
}

/// The key in the `model` section: the key itself, or the variable that has it.
#[derive(Clone, Copy)]
struct OwnKey<'c> {
    text: Option<&'c str>,
    variable: Option<&'c str>,
}

/// The servers with a name at the address, and the one whose key and headers the route can use.
struct Owners<'c> {
    all: Vec<&'c Server>,
    one: Option<&'c Server>,
    /// The key in the `model` section chose the one, or none.
    is_by_key: bool,
}

/// A key, and whether it is from what Hermes calls its pool.
struct Key {
    text: String,
    is_pooled: bool,
}

impl Config {
    /// `_resolve_openrouter_runtime` of Hermes for all but `OpenRouter` as a provider. `chosen` is an address that a
    /// person chose with `/model`.
    pub(super) fn unnamed_place(
        &self,
        wanted: &str,
        chosen: Option<&str>,
    ) -> Result<Place, RouteError> {
        if !is_word_for_custom(wanted) && !["custom", "auto"].contains(&wanted) {
            return Err(if servers::is_vendor(wanted) {
                RouteError::Provider(wanted.to_owned())
            } else {
                RouteError::Unknown(wanted.to_owned())
            });
        }
        let written = self.written_provider();
        let usual = filled(self.model.base_url.clone());
        let is_trusted = usual
            .as_deref()
            .is_some_and(|address| self.is_for_custom(address));
        let is_auto = wanted == "auto";
        let is_custom = !is_auto || is_trusted || self.means_custom();
        let is_unset = written.is_none_or(|name| name == "auto");
        let usual = usual.filter(|_| is_trusted || is_auto && is_unset);
        let chosen = filled(chosen.map(str::to_owned)).filter(|_| wanted == "custom");
        let is_chosen = chosen.is_some();
        let of_variable = || {
            self.env
                .get("CUSTOM_BASE_URL")
                .filter(|_| is_custom || usual.is_some())
        };
        let address = chosen.or_else(of_variable).or_else(|| usual.clone());
        let Some(address) = address else {
            let wanted = wanted.to_owned();
            return Err(match &*wanted {
                "auto" => RouteError::Provider(wanted),
                "custom" => RouteError::NoCredentials(wanted),
                _ => RouteError::NoEndpoint(wanted),
            });
        };
        let base_url = address.trim_end_matches('/').to_owned();
        let url = chat_completions(&base_url).ok_or(RouteError::BaseUrl(address))?;
        let address = Address {
            is_of_settings: usual
                .as_deref()
                .is_some_and(|usual| is_same_text(usual, &base_url)),
            text: &base_url,
            url: url.clone(),
            is_custom,
        };
        let owners = self.owners_of(&base_url);
        let is_usual_left = !is_chosen && usual.is_some() && !address.is_of_settings;
        let key = self.unnamed_key(wanted, &address, &owners, is_usual_left)?;
        if let Some(mode) = self.mode_at(&address, is_chosen, key.is_pooled) {
            return Err(RouteError::ApiMode(mode));
        }
        let headers_of = if is_custom {
            self.holder_of_headers(&owners, &base_url, &key.text)
        } else {
            self.with_headers(&base_url)
        };
        let headers = headers_of.map(Extras::headers_of).transpose()?;
        let named = self.servers_at(&base_url).next();
        let shown = named.filter(|_| wanted == "custom").map(Server::slug);
        Ok(Place {
            shown: shown.unwrap_or_else(|| "custom".to_owned()),
            url,
            key: key.text,
            extras: Extras {
                headers: headers.unwrap_or_default(),
                ..Extras::default()
            },
            base_url,
        })
    }

    pub(super) fn servers_at(&self, base_url: &str) -> impl Iterator<Item = &Server> {
        let all = self.servers().iter();
        all.filter(move |server| servers::is_same_address(&server.base_url, base_url))
    }

    pub(super) fn with_headers(&self, base_url: &str) -> Option<&Server> {
        let mut here = self.servers_at(base_url);
        here.find(|server| !server.headers.is_empty())
    }

    /// The server whose headers go with this key.
    fn holder_of_headers<'c>(
        &'c self,
        owners: &Owners<'c>,
        base_url: &str,
        key: &str,
    ) -> Option<&'c Server> {
        match self.other_holder(owners, key) {
            None if owners.is_by_key => owners.one,
            None => self.with_headers(base_url),
            holder => holder,
        }
    }

    /// The headers for a server that a person chose, which the settings can have under another name by now or not at all
    /// (`get_custom_provider_extra_headers`).
    pub(super) fn headers_for(
        &self,
        wanted: &str,
        base_url: &str,
        key: &str,
    ) -> Result<HeaderMap, RouteError> {
        let named = |server: &&Server| server.is_named(wanted);
        let server = if wanted == "custom" {
            self.holder_of_headers(&self.owners_of(base_url), base_url, key)
        } else {
            let named = self.servers_at(base_url).find(named);
            named.or_else(|| self.with_headers(base_url))
        };
        let headers = server.map(Extras::headers_of).transpose()?;
        Ok(headers.unwrap_or_default())
    }

    /// The key for an address that a person chose while nobody knew one. Here `model.base_url` counts also beside another
    /// `model.provider` (`resolve_provider_client` in `agent/auxiliary_client.py`).
    pub(in crate::gateway) fn key_at(&self, base_url: &str) -> ApiKey {
        let usual = self.model.base_url.as_deref();
        let own = usual
            .filter(|usual| is_same_text(usual, base_url))
            .and_then(|_| {
                let OwnKey { text, variable } = self.own_key();
                let text = text.map(str::to_owned);
                text.or_else(|| self.env.get(variable?))
                    .filter(|key| is_key(key))
            });
        let of_server = || Some(self.unnamed_place("custom", Some(base_url)).ok()?.key);
        own.or_else(of_server).map_or_else(ApiKey::none, ApiKey)
    }

    /// `is_usual_left`: `CUSTOM_BASE_URL` sends the route to another address than `model.base_url`.
    fn unnamed_key(
        &self,
        wanted: &str,
        address: &Address<'_>,
        owners: &Owners<'_>,
        is_usual_left: bool,
    ) -> Result<Key, RouteError> {
        let owner = owners.one.filter(|_| address.is_custom);
        let is_declared = owner.is_some_and(|owner| owner.secret.is_declared());
        // It says in the log what is wrong with the settings of the server, also when another key counts.
        let of_owner = owner.and_then(|owner| self.credential_of(owner));
        let own = self.own_key();
        let own_text = own.text.filter(|text| is_key(text));
        let own_variable = || {
            let key = self.value_of(own.variable, "model");
            key.filter(|key| is_key(key))
        };
        let is_openrouter = is_host(&address.url, "openrouter.ai");
        let usual = if is_openrouter {
            let is_of_others = !owners.all.is_empty() && owners.one.is_none();
            let is_own = address.is_custom && address.is_of_settings && is_of_others;
            let own = is_own.then(|| {
                let variable = own_variable();
                own_text
                    .filter(|text| !text.contains("${"))
                    .map(str::to_owned)
                    .or(variable)
            });
            let of_host = || (!is_declared).then(|| self.key_for_openrouter(&address.url));
            own.flatten().or_else(|| of_host().flatten())
        } else {
            let own = address.is_of_settings.then(|| {
                let variable = own_variable();
                own_text.map(str::to_owned).or(variable)
            });
            let of_host = || {
                let key = key_for(&self.env, &address.url, address.text, true);
                key.filter(|_| !is_declared)
            };
            own.flatten().or_else(of_host)
        };
        let key = usual.or(of_owner);
        if let Some(text) = owner.and_then(|owner| self.pooled_key(owner, address)) {
            return Ok(Key {
                text,
                is_pooled: true,
            });
        }
        let text = match key {
            Some(key) => key,
            None if let Some(owner) = owner.filter(|owner| owner.secret.is_from_a_command) => {
                return Err(RouteError::KeyCommand(owner.name.clone()));
            }
            None if is_openrouter => return Err(RouteError::NoCredentials(wanted.to_owned())),
            None => {
                if let Some(name) = self.model.key_setting.filter(|_| is_usual_left) {
                    tracing::warn!(
                        target: LOG,
                        "model.{name} is declared for model.base_url, but CUSTOM_BASE_URL sends this request to \
                         another endpoint: the key is not sent there and the request carries none, so expect a \
                         401/403. Unset CUSTOM_BASE_URL or give that endpoint its own credential"
                    );
                }
                NO_KEY.to_owned()
            }
        };
        Ok(Key {
            text,
            is_pooled: false,
        })
    }

    /// The key for the list of a server without a name (`custom_catalog_probe_api_key`). The key in the `model` section
    /// goes before all others, also at `OpenRouter`, where a turn does not use it. Hermes uses `CUSTOM_API_KEY` only
    /// here. No server with a name has this address.
    pub(super) fn key_of_list(&self, base_url: &str) -> Option<String> {
        let usual = self.model.base_url.as_deref();
        let is_usual = usual.is_some_and(|usual| is_same_text(usual, base_url));
        let of_host = || key_for(&self.env, &chat_completions(base_url)?, base_url, true);
        let own = || {
            let OwnKey { text, variable } = self.own_key();
            let text = text.map(str::to_owned).filter(|key| is_key(key));
            text.or_else(|| self.value_of(variable, "model").filter(|key| is_key(key)))
        };
        let written = self.written_provider();
        let is_other = written.is_some_and(|name| name != "auto") && !self.means_custom();
        is_usual
            .then(|| own().or_else(|| of_host().filter(|_| !is_other)))
            .flatten()
            .or_else(|| self.env.get("CUSTOM_API_KEY").filter(|key| is_key(key)))
            .or_else(of_host)
    }

    /// The key that the store of keys of Hermes has for the server at the address: the one of the server, or else the
    /// one of the `model` section.
    fn pooled_key(&self, owner: &Server, address: &Address<'_>) -> Option<String> {
        let own = || {
            let is_here = self.is_custom_at(address.text);
            self.model.api_key.as_deref().filter(|_| is_here)
        };
        let key = owner.secret.stored().or_else(own)?;
        // Older settings have a short word here for a server that needs no key.
        let is_sent = is_key(key) || !is_loopback(&address.url);
        Some(if is_sent { key } else { NO_KEY }.to_owned())
    }

    /// `_openrouter_env_binding`.
    fn key_for_openrouter(&self, url: &Url) -> Option<String> {
        let key = |name: &str| self.env.get(name).filter(|key| is_key(key));
        let of_openai = || {
            let key = key("OPENAI_API_KEY")?;
            let base = self.env.get("OPENAI_BASE_URL");
            let base = base.and_then(|base| Url::parse(&base).ok());
            let is_for_it = match base.filter(Url::has_host) {
                Some(base) => base.origin() == url.origin(),
                None => key.starts_with("sk-or-"),
            };
            is_for_it.then_some(key)
        };
        key("OPENROUTER_API_KEY").or_else(of_openai)
    }

    /// `bare_custom_owner`.
    fn owners_of(&self, base_url: &str) -> Owners<'_> {
        let all = self.servers().iter();
        let all: Vec<_> = all
            .filter(|server| is_same_text(&server.base_url, base_url))
            .collect();
        let own = self.own_key();
        // A variable without a value stays in the text as it is.
        let text = own.text.filter(|text| !text.contains("${"));
        let own = OwnKey { text, ..own };
        let is_by_key =
            self.is_custom_at(base_url) && (own.text.is_some() || own.variable.is_some());
        let find = |is_wanted: &dyn Fn(&Server) -> bool| {
            let mut all = all.iter().copied();
            all.find(|server| is_wanted(server))
        };
        let one = if is_by_key {
            find(&|server| self.has_key(server, own))
                .or_else(|| find(&|server| !server.secret.is_declared()))
        } else {
            all.first().copied()
        };
        Owners {
            all,
            one,
            is_by_key,
        }
    }

    /// Another server at the address that has the key of the route: its headers go with its key.
    fn other_holder<'c>(&self, owners: &Owners<'c>, key: &str) -> Option<&'c Server> {
        let key = OwnKey {
            text: Some(key),
            variable: None,
        };
        let has_key = |server: &Server| self.has_key(server, key);
        if owners.one.is_some_and(has_key) {
            return None;
        }
        owners.all.iter().copied().find(|server| has_key(server))
    }

    /// `_entry_holds_credential`: the same key, or the same variable for it.
    fn has_key(&self, server: &Server, own: OwnKey<'_>) -> bool {
        let Secret {
            variable,
            is_from_a_command,
            ..
        } = &server.secret;
        if *is_from_a_command {
            return false;
        }
        let variable = variable.as_deref();
        let text = server.secret.stored();
        if own.text.is_none()
            && text.is_none()
            && own.variable.is_some()
            && own.variable == variable
        {
            return true;
        }
        let key_of = |text: Option<&str>, variable: Option<&str>| {
            let text = text.map(str::to_owned);
            text.or_else(|| self.env.get(variable?))
        };
        let key = key_of(own.text, own.variable);
        key.is_some() && key == key_of(text, variable)
    }

    /// `_entry_credential` without the command that can make a key.
    pub(super) fn credential_of(&self, server: &Server) -> Option<String> {
        let Secret { text, variable, .. } = &server.secret;
        let label = format!("custom provider '{}'", server.name);
        let of_variable = self.value_of(variable.as_deref(), &label);
        let text = text.clone().filter(|key| is_key(key));
        text.or_else(|| of_variable.filter(|key| is_key(key)))
    }

    /// `_key_env_secret`.
    fn value_of(&self, variable: Option<&str>, label: &str) -> Option<String> {
        let name = variable?;
        let key = self.env.get(name);
        if key.is_none() {
            tracing::warn!(
                target: LOG,
                "{label}: key_env {name} is set but the variable is empty/unset — unless another credential is \
                 configured for it, the request carries the placeholder no-key-required and the endpoint will reject it"
            );
        }
        key
    }

    fn own_key(&self) -> OwnKey<'_> {
        OwnKey {
            text: self.model.api_key.as_deref(),
            variable: self.model.key_env.as_deref(),
        }
    }

    /// Whether the settings say `provider: custom` with this address.
    fn is_custom_at(&self, base_url: &str) -> bool {
        let usual = self.model.base_url.as_deref();
        self.written_provider().as_deref() == Some("custom")
            && usual.is_some_and(|usual| is_same_text(usual, base_url))
    }

    /// The way to talk to the server, if it is one that ferrmes cannot use. Hermes takes the one of `OpenAI` only for the
    /// servers that need it (`_resolve_plain_custom_api_mode`), but it also takes it beside a key from its pool.
    fn mode_at(&self, address: &Address<'_>, is_chosen: bool, is_pooled: bool) -> Option<String> {
        let mode = self.model.api_mode.clone();
        let mode = mode.filter(|_| address.is_of_settings || !is_chosen)?;
        if mode == "chat_completions" {
            return None;
        }
        let is_checked = address.is_custom && !is_pooled;
        if mode == "codex_responses" && is_checked && !speaks_responses(&address.url) {
            tracing::info!(
                target: LOG,
                "Ignoring persisted custom api_mode=codex_responses for non-OpenAI endpoint {}",
                address.text
            );
            return None;
        }
        Some(mode)
    }
}

/// `_norm_url`: only the space around an address and the last slash do not count.
pub(super) fn is_same_text(one: &str, other: &str) -> bool {
    let plain = |address: &str| address.trim().trim_end_matches('/').to_owned();
    plain(one) == plain(other)
}

/// The hosts whose usual way to talk is the one of `OpenAI` (`_detect_api_mode_for_url`).
fn speaks_responses(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    [
        "api.x.ai",
        "cli-chat-proxy.grok.com",
        "api.meta.ai",
        "api.router.com",
    ]
    .contains(&host)
        || is_host(url, "api.openai.com")
}
