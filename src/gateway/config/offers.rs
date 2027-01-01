//! The servers on the card of `/model`, with the models that the settings name for them. No server answers here.
//!
//! The rules are from `hermes_cli/model_switch_providers.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::{
    collections::{BTreeMap, BTreeSet},
    net::Ipv4Addr,
};

use ferrmes_redact::python::is_space;
use ferrmes_yaml::Yaml;
use reqwest::Url;

use super::{
    ApiKey, Config, Environment, NO_KEY, apply_overlay, chat_completions, filled, is_key, key_for,
    unnamed::is_same_text,
};
use crate::gateway::{
    catalog::{Endpoint, Header, Ollama, Source},
    servers::{self, Secret},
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
    /// For a server of the older list.
    pub(in crate::gateway) entry: Option<OldEntry>,
}

impl Offer {
    /// A name with a space is no model of a public server, and Hermes refuses it there (`drop_unofferable_model_ids`).
    pub(in crate::gateway) fn drop_refused_names(&mut self) {
        let name = self.slug.trim().to_lowercase();
        let is_own = name == CUSTOM || name.starts_with("custom:") || OWN_SERVERS.contains(&&*name);
        if !is_own && !is_in_own_network(&self.base_url) {
            self.models.retain(|model| !model.contains(is_space));
        }
    }
}

/// `_SELF_HOSTED_PROVIDERS`, with the other spellings that Hermes knows.
const OWN_SERVERS: [&str; 9] = [
    "lmstudio",
    "lm-studio",
    "lm_studio",
    "ollama",
    "local",
    "vllm",
    "llamacpp",
    "llama.cpp",
    "llama-cpp",
];

/// `_non_public_host`
fn is_in_own_network(address: &str) -> bool {
    const ENDINGS: [&str; 6] = [
        ".localhost",
        ".local",
        ".lan",
        ".internal",
        ".home",
        ".localdomain",
    ];
    let address = address.trim();
    let url = if address.contains("://") {
        Url::parse(address)
    } else {
        Url::parse(&format!("http://{address}"))
    };
    let Ok(url) = url else {
        return false;
    };
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private() || ip.is_unspecified();
    }
    // An address of version 6 has no dot either.
    !host.is_empty() && (!host.contains('.') || ENDINGS.iter().any(|end| host.ends_with(end)))
}

/// What tells the entries for one server in `custom_providers:`.
#[derive(Clone)]
pub(in crate::gateway) struct OldEntry {
    address: String,
    secret: String,
    api_mode: Option<String>,
    headers: BTreeMap<String, String>,
    env: Environment,
}

impl OldEntry {
    /// The places of its entries in the list of the file. Only the ones count that have no `models` of the person and
    /// not these `models` yet (`_save_discovered_models_to_config`).
    pub(in crate::gateway) fn places_without(&self, file: &Yaml, models: &[String]) -> Vec<usize> {
        let file = apply_overlay(file, None, &self.env);
        let Some(Yaml::List(entries)) = file.get("custom_providers") else {
            return Vec::new();
        };
        let is_ours = |entry: &Yaml| {
            let address = text(entry, &["base_url", "url"]).unwrap_or_default();
            let headers = || BTreeMap::from_iter(servers::headers(entry));
            matches!(entry, Yaml::Map(_))
                && plain(&address) == self.address
                && mode_of(entry) == self.api_mode
                && (self.headers.is_empty() || headers() == self.headers)
                && secret_of(entry).1 == self.secret
                && !has_models(entry, models)
        };
        let places = entries.iter().enumerate();
        let places = places.filter(|(_, entry)| is_ours(entry));
        places.map(|(place, _)| place).collect()
    }
}

/// `_discovered_catalog_stale`, the other way round.
fn has_models(entry: &Yaml, found: &[String]) -> bool {
    let found: Vec<_> = found.iter().cloned().map(Yaml::Text).collect();
    let is_found = entry.get("models_discovered") == Some(&Yaml::Bool(true));
    match entry.get("models") {
        Some(models @ Yaml::Map(names)) => {
            let has_old_mark =
                models.get("__discovered_model_catalog__") == Some(&Yaml::Bool(true));
            !has_old_mark && (!is_found || names.iter().map(|(name, _)| name).eq(&found))
        }
        Some(Yaml::List(names)) => {
            let has_notes = names.iter().any(|name| matches!(name, Yaml::Map(_)));
            has_notes || *names == found
        }
        _ => false,
    }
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

/// `_entry_api_mode`
fn mode_of(entry: &Yaml) -> Option<String> {
    text(entry, &["api_mode", "transport"]).map(|mode| mode.to_lowercase())
}

/// Where the key of an entry is, also as one word (`_entry_credentials`).
fn secret_of(entry: &Yaml) -> (Secret, String) {
    let command = text(entry, &["key_cmd"]);
    let secret = Secret {
        text: text(entry, &["api_key"]),
        variable: text(entry, &["key_env", "api_key_env"]),
        is_from_a_command: command.is_some(),
    };
    let word = word_for(&secret) + &command.unwrap_or_default();
    (secret, word)
}

fn word_for(secret: &Secret) -> String {
    match secret {
        Secret {
            is_from_a_command: true,
            ..
        } => FROM_A_COMMAND.to_owned(),
        Secret {
            text: Some(key), ..
        } => key.clone(),
        Secret {
            variable: Some(name),
            ..
        } => format!("env:{name}"),
        _ => String::new(),
    }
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
            let (secret, word) = secret_of(entry);
            let mut headers = servers::headers(entry);
            headers.sort();
            let group = GroupKey {
                address: plain(&base_url),
                secret: word,
                api_mode: mode_of(entry),
                headers,
                prefix: String::new(),
            };
            let group = group_of(&mut groups, group, |key| Group {
                key,
                slug: slug.clone(),
                name: group_name(&name),
                is_asked: !base_url.is_empty() && servers::is_asked(entry),
                base_url,
                api_key: self.key_in(&secret),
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
            let mut headers = server.headers.clone();
            headers.sort();
            let key = GroupKey {
                address: address.clone(),
                secret: word_for(&server.secret),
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
            group.api_key = group.api_key.take().or_else(|| self.key_in(&server.secret));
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
            let entry = OldEntry {
                address: plain(&group.base_url),
                secret: group.key.secret.clone(),
                api_mode: group.key.api_mode.clone(),
                headers: group.key.headers.iter().cloned().collect(),
                env: self.env.clone(),
            };
            let mut row = self.offer(group, asked_as.to_owned(), is_current);
            row.entry = Some(entry);
            rows.offers.push(row);
        }
    }

    fn offer(&self, group: Group, asked_as: String, is_current: bool) -> Offer {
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
            entry: None,
        }
    }

    /// ferrmes has no key from a command yet.
    fn key_in(&self, secret: &Secret) -> Option<String> {
        let variable = || self.env.get(secret.variable.as_deref()?);
        let key = secret.text.clone().or_else(variable);
        key.filter(|_| !secret.is_from_a_command)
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
            key: self.key_in(&secret_of(entry).0),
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

    /// Whether the name is a key of `providers:`, which finds this server and no other.
    pub(in crate::gateway) fn has_entry(&self, name: &str) -> bool {
        servers::of_key(&self.file, name).is_some()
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

/// A key cannot start so.
const FROM_A_COMMAND: &str = "\u{0}command:";

/// `_models_config_is_allowlist`. A list that Hermes got from the server itself is no list of the person.
fn is_pinned(entry: &Yaml, listed: &[String]) -> bool {
    let is_found = entry.get("models_discovered") == Some(&Yaml::Bool(true));
    let is_list = matches!(entry.get("models"), Some(Yaml::Text(_) | Yaml::List(_)));
    is_list && !is_found && !listed.is_empty()
}

#[cfg(test)]
mod tests {
    use super::is_in_own_network;

    /// `provider_allows_model_whitespace` in `hermes_cli/models_validate.py` gave these answers for a server with a name.
    #[test]
    fn names_with_spaces_are_for_servers_in_the_own_network() {
        let own = [
            "http://10.0.0.1/v1",
            "http://172.20.0.1./v1",
            "http://192.168.1.2:8080",
            "http://0.0.0.0:1/v1",
            "http://[::1]/v1",
            "http://[fe80::1]/v1",
            "http://a.LAN:80/v1",
            "http://x.localhost",
            "box:8080/v1",
        ];
        let public = [
            "",
            "example.com/v1",
            "https://api.example.com/v1",
            "http://1.2.3.4/v1",
            "http://172.32.0.1/v1",
            "http://lan.example.com",
        ];
        for address in own {
            assert!(is_in_own_network(address), "{address}");
        }
        for address in public {
            assert!(!is_in_own_network(address), "{address}");
        }
    }
}
