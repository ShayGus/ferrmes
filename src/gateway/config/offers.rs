//! The servers on the card of `/model`, with the models that the settings name for them. No server answers here.
//!
//! The rules are from `hermes_cli/model_switch_providers.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::collections::BTreeSet;

use ferrmes_yaml::Yaml;

use super::{
    ApiKey, Config, NO_KEY, chat_completions, filled, is_key, key_for, unnamed::is_same_text,
};
use crate::gateway::{
    catalog::{Endpoint, Header, Ollama, Source},
    servers::{self, Server},
};

const CUSTOM: &str = "custom";

/// What the conversation uses while the person asks for the card.
pub(in crate::gateway) struct Current<'c> {
    pub(in crate::gateway) provider: &'c str,
    pub(in crate::gateway) base_url: &'c str,
    pub(in crate::gateway) model: &'c str,
}

/// One server on the card.
pub(in crate::gateway) struct Offer {
    /// The name of the server after `--provider`.
    pub(in crate::gateway) slug: String,
    pub(in crate::gateway) name: String,
    pub(in crate::gateway) base_url: String,
    pub(in crate::gateway) is_current: bool,
    /// The ones of the settings, until the server gives its own.
    pub(in crate::gateway) models: Vec<String>,
    /// The settings have a list, and not only notes about single models.
    pub(in crate::gateway) is_pinned: bool,
    pub(in crate::gateway) from: Source,
    pub(in crate::gateway) endpoint: Endpoint,
    /// For a server of the older list: where its key is.
    pub(in crate::gateway) secret: Option<String>,
}

/// The entries of the settings for one server.
struct Group {
    key: GroupKey,
    slug: String,
    name: String,
    /// The address as the first entry writes it.
    base_url: String,
    api_key: Option<String>,
    api_mode: Option<String>,
    is_asked: bool,
    is_pinned: bool,
    models: Vec<String>,
    full_names: Vec<String>,
    aliases: BTreeSet<String>,
}

#[derive(PartialEq, Eq)]
struct GroupKey {
    address: String,
    secret: String,
    api_mode: Option<String>,
    headers: Vec<Header>,
    /// Only for the older list.
    prefix: String,
}

impl Group {
    fn add(&mut self, usual: Option<String>, listed: Vec<String>) {
        add_new(&mut self.models, usual);
        add_new(&mut self.models, listed);
        // A list of models for a fall back stays as one name, and each of its models gets its own.
        let several: Vec<_> = self
            .models
            .iter()
            .filter(|name| name.contains(','))
            .collect();
        let parts = several.into_iter().flat_map(|name| name.split(','));
        let parts: Vec<_> = parts.map(|name| name.trim().to_owned()).collect();
        add_new(&mut self.models, parts);
    }
}

fn add_new(models: &mut Vec<String>, more: impl IntoIterator<Item = String>) {
    for name in more {
        if !name.is_empty() && !models.contains(&name) {
            models.push(name);
        }
    }
}

/// Finds the group of an entry, or makes it.
fn group_of(
    groups: &mut Vec<Group>,
    key: GroupKey,
    new: impl FnOnce(GroupKey) -> Group,
) -> &mut Group {
    let found = groups.iter().position(|group| group.key == key);
    let index = found.unwrap_or_else(|| {
        groups.push(new(key));
        groups.len() - 1
    });
    &mut groups[index]
}

/// The rows so far, and the names that are taken.
struct Rows<'c> {
    current: &'c Current<'c>,
    offers: Vec<Offer>,
    slugs: BTreeSet<String>,
    /// The names and the addresses in `providers:`.
    places: BTreeSet<(String, String)>,
}

impl Rows<'_> {
    fn is_current(&self, slug: &str, aliases: &BTreeSet<String>, address: &str) -> bool {
        let current = self.current.provider.to_lowercase();
        slug.trim().to_lowercase() == current
            || aliases.contains(&current)
            || current == CUSTOM && self.is_at_current(address)
    }

    fn is_at_current(&self, address: &str) -> bool {
        !self.current.base_url.is_empty() && plain(self.current.base_url) == plain(address)
    }

    fn place(name: &str, address: &str) -> Option<(String, String)> {
        let place = (name.trim().to_lowercase(), plain(address));
        (!place.0.is_empty() && !place.1.is_empty()).then_some(place)
    }
}

/// `_norm_url`
fn plain(address: &str) -> String {
    address.trim().trim_end_matches('/').to_lowercase()
}

/// `_display_prefix`: Hermes writes the model behind such a mark.
fn prefix(name: &str) -> &str {
    let marks = ["—", " - "];
    let parts = marks.iter().find_map(|mark| name.split_once(mark));
    parts.map_or(name, |(prefix, _)| prefix.trim())
}

/// `_group_display_name`: also without the number of a version and what stands behind it.
fn group_name(name: &str) -> String {
    let prefix = prefix(name);
    let words: Vec<_> = prefix.split_whitespace().collect();
    let has_digit = |word: &&str| {
        let word = word.trim_matches(['.', ',', '(', ')']);
        word.chars().any(char::is_numeric)
    };
    let short = match words.iter().position(has_digit) {
        Some(end) if end >= 2 => words[..end].join(" "),
        _ => prefix.to_owned(),
    };
    if short.is_empty() {
        name.to_owned()
    } else {
        short
    }
}

fn text(entry: &Yaml, names: &[&str]) -> Option<String> {
    let value = names
        .iter()
        .find_map(|name| servers::filled(entry.get(name)))?;
    filled(Some(value.to_text()))
}

impl Config {
    /// The rows of the card (`list_authenticated_providers`), without the vendors that ferrmes cannot use.
    pub(in crate::gateway) fn offers(&self, current: &Current<'_>) -> Vec<Offer> {
        let mut rows = Rows {
            current,
            offers: Vec::new(),
            slugs: BTreeSet::new(),
            places: BTreeSet::new(),
        };
        self.add_servers(&mut rows);
        self.add_unnamed(&mut rows);
        self.add_old_servers(&mut rows);
        let entries = servers::entries(&self.file).iter();
        let off =
            entries.filter(|(_, entry)| matches!(entry, Yaml::Map(_)) && !servers::is_on(entry));
        let off: BTreeSet<_> = off
            .map(|(key, _)| key.to_text().trim().to_lowercase())
            .collect();
        rows.offers
            .retain(|row| !off.contains(&row.slug.to_lowercase()));
        rows.offers
    }

    /// `_lap_user_provider_rows`: the entries of `providers:`.
    fn add_servers(&self, rows: &mut Rows<'_>) {
        let mut groups: Vec<Group> = Vec::new();
        let entries = servers::entries(&self.file).iter();
        for (key, entry) in entries.filter(|(_, entry)| servers::is_on(entry)) {
            let Some(slug) = filled(Some(key.to_text())) else {
                continue;
            };
            let name = filled(
                entry
                    .get("name")
                    .filter(|name| **name != Yaml::Null)
                    .map(Yaml::to_text),
            );
            let name = name.unwrap_or_else(|| slug.clone());
            let base_url = text(entry, &["base_url", "api", "url"]).unwrap_or_default();
            let (api_key, secret) = self.secret_of(entry);
            let mut headers = servers::headers(entry);
            headers.sort();
            let group = GroupKey {
                address: plain(&base_url),
                secret,
                api_mode: text(entry, &["api_mode", "transport"]).map(|mode| mode.to_lowercase()),
                headers,
                prefix: String::new(),
            };
            let group = group_of(&mut groups, group, |key| Group {
                key,
                slug: slug.clone(),
                name: group_name(&name),
                is_asked: !base_url.is_empty() && servers::is_asked(entry),
                base_url,
                api_key,
                api_mode: text(entry, &["api_mode"]),
                is_pinned: false,
                models: Vec::new(),
                full_names: Vec::new(),
                aliases: BTreeSet::new(),
            });
            let listed = servers::listed_models(entry.get("models"));
            group.is_pinned |= is_pinned(entry, &listed);
            group.add(text(entry, &["default_model", "model"]), listed);
            group.aliases.extend(servers::names(&name, Some(&slug)));
            group.full_names.push(name);
        }
        for group in groups {
            let Group {
                slug,
                name,
                base_url,
                aliases,
                ..
            } = &group;
            let is_current = rows.is_current(slug, aliases, base_url);
            let is_ollama = ["ollama", "custom:ollama"].contains(&&*slug.to_lowercase());
            rows.slugs.insert(slug.to_lowercase());
            rows.slugs.extend(aliases.iter().cloned());
            for full in &group.full_names {
                if let Some(place) = Rows::place(full, base_url) {
                    rows.places.insert(place);
                    rows.slugs.insert(servers::slug(full));
                }
            }
            rows.places.extend(Rows::place(name, base_url));
            let asked_as = if is_ollama {
                slug.clone()
            } else {
                CUSTOM.to_owned()
            };
            let row = self.offer(group, asked_as, is_current);
            rows.offers.push(row);
        }
    }

    /// `_lap_bare_custom_row`: the server of `model.base_url`, which has no name.
    fn add_unnamed(&self, rows: &mut Rows<'_>) {
        let usual = || {
            let model = self.file.get("model")?;
            let text = |name: &str| text(model, &[name]);
            let is_custom = text("provider")?.to_lowercase() == CUSTOM;
            let model = match model.get("default") {
                Some(model) => Some(model.to_text()),
                None => text("name"),
            };
            is_custom.then_some((text("base_url")?, model.unwrap_or_default()))
        };
        let Current {
            provider,
            base_url,
            model,
        } = *rows.current;
        let is_here = provider.eq_ignore_ascii_case(CUSTOM) && !base_url.is_empty();
        let place = if is_here {
            Some((base_url.to_owned(), model.to_owned()))
        } else {
            usual()
        };
        let Some((address, model)) = place.filter(|_| !rows.slugs.contains(CUSTOM)) else {
            return;
        };
        let mut servers = self.servers().iter();
        if servers.any(|server| plain(&server.base_url) == plain(&address)) {
            return;
        }
        let address = address.trim().trim_end_matches('/').to_owned();
        let group = Group {
            key: GroupKey {
                address: plain(&address),
                secret: String::new(),
                api_mode: None,
                headers: Vec::new(),
                prefix: String::new(),
            },
            slug: CUSTOM.to_owned(),
            name: "Custom endpoint".to_owned(),
            api_key: self.key_of_unnamed_list(&address),
            api_mode: None,
            is_asked: true,
            is_pinned: false,
            models: filled(Some(model)).into_iter().collect(),
            full_names: Vec::new(),
            aliases: BTreeSet::new(),
            base_url: address,
        };
        rows.slugs.insert(CUSTOM.to_owned());
        rows.offers
            .push(self.offer(group, CUSTOM.to_owned(), is_here));
    }

    /// `_lap_custom_provider_rows`: the older list, and each entry of `providers:` that has no row yet.
    fn add_old_servers(&self, rows: &mut Rows<'_>) {
        let mut groups: Vec<Group> = Vec::new();
        for server in self.servers() {
            let address = server.base_url.trim().trim_end_matches('/').to_owned();
            if address.is_empty() {
                continue;
            }
            let prefix = prefix(&server.name);
            let name = if prefix.is_empty() {
                &*server.name
            } else {
                prefix
            };
            let (api_key, secret) = self.secret_of_server(server);
            let mut headers = server.headers.clone();
            headers.sort();
            let key = GroupKey {
                address: address.clone(),
                secret,
                api_mode: server.api_mode.clone(),
                headers,
                prefix: prefix.to_lowercase(),
            };
            let group = group_of(&mut groups, key, |key| Group {
                slug: servers::slug(server.key.as_deref().unwrap_or(name)),
                name: name.to_owned(),
                base_url: address,
                api_key: None,
                api_mode: key.api_mode.clone(),
                key,
                is_asked: true,
                is_pinned: false,
                models: Vec::new(),
                full_names: Vec::new(),
                aliases: BTreeSet::new(),
            });
            group.api_key = group.api_key.take().or(api_key);
            group.is_asked &= server.is_asked;
            group
                .aliases
                .extend(servers::names(&server.name, server.key.as_deref()));
            group.add(server.usual_model.clone(), server.listed_models());
        }
        let here = groups
            .iter()
            .filter(|group| rows.is_at_current(&group.base_url));
        let is_only_one_here = here.count() == 1;
        let mut ours = BTreeSet::new();
        for mut group in groups {
            let is_ours = ours.contains(&group.slug);
            if rows.slugs.contains(&group.slug) && !is_ours {
                continue;
            }
            if is_ours {
                let others =
                    (2..rows.slugs.len() + 3).map(|number| format!("{}-{number}", group.slug));
                let free = others.into_iter().find(|slug| !rows.slugs.contains(slug));
                group.slug = free.unwrap_or(group.slug);
            }
            let place = Rows::place(&group.name, &group.base_url);
            if place.is_some_and(|place| rows.places.contains(&place)) {
                continue;
            }
            let address = if is_only_one_here {
                &*group.base_url
            } else {
                ""
            };
            let is_current = rows.is_current(&group.slug, &group.aliases, address);
            let is_ollama = group.slug == "ollama" || group.name.eq_ignore_ascii_case("ollama");
            ours.insert(group.slug.clone());
            rows.slugs.insert(group.slug.clone());
            let asked_as = if is_ollama { "ollama" } else { CUSTOM };
            let secret = group.key.secret.clone();
            let mut row = self.offer(group, asked_as.to_owned(), is_current);
            row.secret = Some(secret);
            rows.offers.push(row);
        }
    }

    fn offer(&self, group: Group, asked_as: String, is_current: bool) -> Offer {
        // ferrmes has no key from a command yet.
        let has_no_key = group.key.secret.starts_with(FROM_A_COMMAND);
        let has_reason = group.api_key.is_some() || !group.is_pinned;
        let from = if !group.is_asked || has_no_key {
            Source::Settings
        } else if is_current && has_reason {
            Source::Server
        } else {
            Source::Disk
        };
        Offer {
            endpoint: Endpoint {
                name: asked_as,
                base_url: group.base_url.trim().trim_end_matches('/').to_owned(),
                key: group.api_key,
                headers: group.key.headers,
                api_mode: group.api_mode,
                ollama: self.ollama(),
            },
            slug: group.slug,
            name: group.name,
            base_url: group.base_url,
            is_current,
            models: group.models,
            is_pinned: group.is_pinned,
            from,
            secret: None,
        }
    }

    /// The key of an entry, and a text that says where it is (`_entry_credentials`).
    fn secret_of(&self, entry: &Yaml) -> (Option<String>, String) {
        if let Some(command) = text(entry, &["key_cmd"]) {
            return (None, format!("{FROM_A_COMMAND}{command}"));
        }
        self.key_and_place(
            text(entry, &["api_key"]),
            text(entry, &["key_env", "api_key_env"]),
        )
    }

    fn secret_of_server(&self, server: &Server) -> (Option<String>, String) {
        if server.secret.is_from_a_command {
            return (None, FROM_A_COMMAND.to_owned());
        }
        self.key_and_place(server.secret.text.clone(), server.secret.variable.clone())
    }

    fn key_and_place(
        &self,
        key: Option<String>,
        variable: Option<String>,
    ) -> (Option<String>, String) {
        let place = match (&key, &variable) {
            (Some(key), _) => key.clone(),
            (None, Some(name)) => format!("env:{name}"),
            (None, None) => String::new(),
        };
        (key.or_else(|| self.env.get(&variable?)), place)
    }

    /// `providers.ollama`, which says for every other server whether it is an Ollama.
    fn ollama(&self) -> Ollama {
        let entry = self
            .file
            .get("providers")
            .and_then(|servers| servers.get("ollama"));
        let Some(entry) = entry else {
            return Ollama::default();
        };
        Ollama {
            base_url: text(entry, &["base_url", "api", "url"]).unwrap_or_default(),
            headers: servers::headers(entry),
            key: self.secret_of(entry).0,
        }
    }

    /// The key for the list of a server without a name (`custom_catalog_probe_api_key`). Hermes uses `CUSTOM_API_KEY`
    /// only here, and never for a turn.
    fn key_of_unnamed_list(&self, base_url: &str) -> Option<String> {
        let usual = self.model.base_url.as_deref();
        if usual.is_some_and(|usual| is_same_text(usual, base_url)) {
            let place = self.unnamed_place("auto", None);
            let place = place.or_else(|_| self.unnamed_place(CUSTOM, None));
            let key = place.ok().map(|place| place.key);
            if let Some(key) = key.filter(|key| key != NO_KEY) {
                return Some(key);
            }
        }
        let other = self.env.get("CUSTOM_API_KEY").filter(|key| is_key(key));
        other.or_else(|| key_for(&self.env, &chat_completions(base_url)?, base_url, true))
    }

    /// The server of a choice, as `/model` asks it about a name. `named` is the word that the person wrote for it.
    pub(in crate::gateway) fn endpoint(
        &self,
        provider: &str,
        named: Option<&str>,
        base_url: &str,
        key: &ApiKey,
    ) -> Endpoint {
        let words = [named, Some(provider)].into_iter().flatten();
        let mut entries = words.filter_map(|name| self.entry_of(name));
        let headers = entries.next().map(servers::headers);
        let provider = provider.to_lowercase();
        Endpoint {
            name: if provider.starts_with(CUSTOM) {
                provider
            } else {
                format!("custom:{provider}")
            },
            base_url: base_url.trim().trim_end_matches('/').to_owned(),
            key: (!key.is_unknown()).then(|| key.secret().to_owned()),
            headers: headers.unwrap_or_default(),
            api_mode: None,
            ollama: self.ollama(),
        }
    }

    fn entry_of(&self, name: &str) -> Option<&Yaml> {
        let mut entries = servers::entries(&self.file).iter();
        let entry = entries.find(|(key, _)| key.to_text().trim() == name);
        entry.map(|(_, entry)| entry)
    }

    /// The key that the settings write for a server of `providers:`, also while it is off.
    pub(in crate::gateway) fn key_of_entry(&self, name: &str) -> Option<ApiKey> {
        let server = servers::of_key(&self.file, name)?;
        self.credential_of(&server).map(ApiKey)
    }

    /// Whether the settings name the model for this server (`_config_declares_model`). Each letter counts.
    pub(in crate::gateway) fn names_model(
        &self,
        model: &str,
        provider: &str,
        base_url: &str,
    ) -> bool {
        let entry = self
            .entry_of(provider)
            .filter(|entry| servers::is_on(entry));
        let listed = servers::listed_models(entry.and_then(|entry| entry.get("models")));
        let provider = provider.to_lowercase();
        listed.iter().any(|name| name == model)
            || self.servers().iter().any(|server| {
                let is_meant = server.is_named(&provider) || server.base_url == base_url;
                let mut names = server
                    .listed_models()
                    .into_iter()
                    .chain(server.usual_model.clone());
                is_meant && names.any(|name| name == model)
            })
    }
}

const FROM_A_COMMAND: &str = "command:";

/// `_models_config_is_allowlist`. A list that Hermes got from the server itself is no list of the person.
fn is_pinned(entry: &Yaml, listed: &[String]) -> bool {
    let is_found = entry.get("models_discovered") == Some(&Yaml::Bool(true));
    let is_list = matches!(entry.get("models"), Some(Yaml::Text(_) | Yaml::List(_)));
    is_list && !is_found && !listed.is_empty()
}
