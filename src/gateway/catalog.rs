//! The models that a model server lists: for the card of `/model`, and to check a name that a person wrote.
//!
//! The rules, the texts and the file `provider_models_cache.json` are from `hermes_cli/models.py`,
//! `hermes_cli/models_local.py`, `hermes_cli/models_validate.py` and `hermes_cli/chat_catalog.py` of Hermes Agent
//! v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, TryLockError},
    io,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime},
};

use blake2::{
    Blake2b,
    digest::{Digest, consts::U8},
};
use ferrmes_channels::publish_private;
use ferrmes_file_tools::close_matches;
use ferrmes_tools::json_fmt::python_json;
use regex::Regex;
use reqwest::Url;
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;
use tracing::debug;

use super::{
    dialect::is_host,
    llm::{LlmClient, Unlisted},
    python_type_name,
};

const LOG: &str = "hermes_cli.models";
const HOUR: Duration = Duration::from_hours(1);
/// Until then, an old list is better than to wait.
const OLDEST: Duration = Duration::from_hours(7 * 24);
const OLLAMA_LASTS: Duration = Duration::from_mins(5);
const OLLAMA_FAILURE_LASTS: Duration = Duration::from_secs(30);
/// A server that did not answer at all is not asked again so soon.
const SILENCE_LASTS: Duration = Duration::from_mins(1);
pub(super) const LONGEST_FOR_A_CARD: Duration = Duration::from_millis(1500);
pub(super) const LONGEST_FOR_A_NAME: Duration = Duration::from_secs(5);
const LONGEST_FOR_OLLAMA: Duration = Duration::from_secs(2);
const LONGEST_TO_KNOW_OLLAMA: Duration = Duration::from_millis(500);
const LONGEST_LOCK: Duration = Duration::from_secs(10);
const PORT_OF_OLLAMA: u16 = 11434;

/// The parts of a name that say that the model draws or films.
static DRAWS: LazyLock<Regex> = LazyLock::new(|| {
    const NAMES: &str = "image(?:[/_.-]gen(?:eration)?)?|video(?:[/_.-]gen(?:eration)?)?|\
                         text[/_.-]to[/_.-](?:image|video)|stable-diffusion|sdxl|flux";
    #[expect(clippy::expect_used, reason = "a constant pattern, and a test uses it")]
    Regex::new(&format!("(?i)(?:^|[/_.-])(?:{NAMES})(?:$|[/_.-])")).expect("a valid pattern")
});

/// A name and a value. The values can be secrets, so they never go into a log.
pub(super) type Header = (String, String);

const KEY_HEADER: &str = "Authorization";

/// `providers.ollama`: the server there is an Ollama, whatever its port.
#[derive(Clone, Default)]
pub(super) struct Ollama {
    pub(super) base_url: String,
    /// What each question to this server carries.
    pub(super) headers: Vec<Header>,
    pub(super) key: Option<String>,
}

/// The provider that stands for the server of the `model` section. Its list decides which names a person can choose.
pub(super) const AUTO: &str = "auto";

/// A model server, with what a question about its models carries.
#[derive(Clone)]
pub(super) struct Endpoint {
    /// The name that Hermes uses for the server while it asks. Some names mean an Ollama.
    pub(super) name: String,
    pub(super) base_url: String,
    /// A text for a server without a key goes to the server too.
    pub(super) key: Option<String>,
    /// The ones of the settings. They come last, so one of them can take the place of the key.
    pub(super) headers: Vec<Header>,
    pub(super) api_mode: Option<String>,
    pub(super) ollama: Ollama,
}

impl Endpoint {
    /// `_parse_openrouter_preset`: the name to look for in the list. A preset of `OpenRouter` belongs to one account, so
    /// the list does not have it. `None`: the name is only a preset.
    fn listed_name<'n>(&self, model: &'n str) -> Result<Option<&'n str>, String> {
        const MARK: &str = "@preset/";
        let is_openrouter =
            Url::parse(&self.base_url).is_ok_and(|url| is_host(&url, "openrouter.ai"));
        let mut parts = model.split(MARK);
        let (base, preset) = (parts.next().unwrap_or(model), parts.next());
        let Some(preset) = preset.filter(|_| is_openrouter) else {
            return Ok(Some(model));
        };
        let is_sign = |sign: char| sign.is_ascii_alphanumeric() || "._~-".contains(sign);
        if preset.is_empty() || !preset.chars().all(is_sign) || parts.next().is_some() {
            return Err(
                "OpenRouter preset slugs must be non-empty URL-safe identifiers using only letters, digits, '.', \
                 '_', '~', or '-'."
                    .to_owned(),
            );
        }
        Ok(Some(base).filter(|base| !base.is_empty()))
    }

    /// `_root_for_ollama_native_api`
    fn root(&self) -> &str {
        root_of_ollama(&self.base_url)
    }

    /// `should_use_ollama_native_catalog`, without the question to the server.
    fn may_be_ollama(&self) -> Certainty {
        let Ok(root) = Url::parse(self.root()) else {
            return Certainty::No;
        };
        let host = root.host_str().unwrap_or_default();
        if host == "ollama.com" || host.ends_with(".ollama.com") {
            return Certainty::No;
        }
        let name = self.name.to_lowercase();
        let has_name = name.starts_with("custom:") && name.ends_with("-ollama")
            || name == "custom:ollama"
            || name == "ollama" && self.ollama.base_url.is_empty();
        if has_name || self.is_ollama_of_settings() {
            Certainty::Yes
        } else if name == "ollama" || root.port() == Some(PORT_OF_OLLAMA) {
            Certainty::IfItAnswers
        } else {
            Certainty::No
        }
    }

    /// `_same_ollama_native_root`
    fn is_ollama_of_settings(&self) -> bool {
        let root = |address: &str| {
            let url = Url::parse(root_of_ollama(address.trim_end_matches('/'))).ok()?;
            let path = url.path().trim_end_matches('/').to_owned();
            Some((url.origin(), path))
        };
        root(&self.ollama.base_url).is_some_and(|other| root(&self.base_url) == Some(other))
    }

    /// The headers for `/models`.
    fn all_headers(&self) -> Vec<Header> {
        let key = self.key.iter().flat_map(|key| {
            if self.api_mode.as_deref() == Some("anthropic_messages") {
                let version = ("anthropic-version", "2023-06-01".to_owned());
                vec![("x-api-key", key.clone()), version]
            } else {
                vec![(KEY_HEADER, format!("Bearer {key}"))]
            }
        });
        let key = key.map(|(name, value)| (name.to_owned(), value));
        key.chain(self.headers.iter().cloned()).collect()
    }

    /// The headers for the list of an Ollama (`_get_ollama_native_headers`). A later one replaces an earlier one.
    fn headers_of_ollama(&self) -> Vec<Header> {
        let is_usual = self.is_ollama_of_settings();
        let usual = self.ollama.headers.iter().filter(|_| is_usual).cloned();
        let mut usual: Vec<_> = usual.collect();
        let is_for_key = |(name, _): &Header| name.eq_ignore_ascii_case(KEY_HEADER);
        let usual_key = self.ollama.key.as_ref().filter(|_| is_usual);
        let usual_key = usual_key.filter(|_| !usual.iter().any(is_for_key));
        if let Some(key) = self.key.as_ref().or(usual_key) {
            usual.retain(|header| !is_for_key(header));
            usual.push((KEY_HEADER.to_owned(), format!("Bearer {key}")));
        }
        let is_ours = |(name, _): &Header| {
            let mut ours = self.headers.iter();
            ours.any(|(other, _)| other.eq_ignore_ascii_case(name))
        };
        usual.retain(|header| !is_ours(header));
        usual.extend(self.headers.iter().cloned());
        usual
    }

    /// `base`, and the same with or without `/v1`.
    fn other_base(&self) -> String {
        match self.base_url.strip_suffix("/v1") {
            Some(base) => base.trim_end_matches('/').to_owned(),
            None => format!("{}/v1", self.base_url),
        }
    }

    /// `_custom_endpoint_fingerprint`
    fn fingerprint(&self) -> String {
        let headers: BTreeMap<_, _> = self.headers.iter().cloned().collect();
        let text = format!(
            "{}|{}|{}",
            self.key.as_deref().unwrap_or_default(),
            self.api_mode.as_deref().unwrap_or_default(),
            python_json(&headers)
        );
        base16ct::lower::encode_string(&Blake2b::<U8>::digest(text))
    }

    fn row_name(&self) -> String {
        format!(
            "custom:{}#{}",
            self.base_url.to_lowercase(),
            self.fingerprint()
        )
    }
}

enum Certainty {
    Yes,
    IfItAnswers,
    No,
}

fn root_of_ollama(base_url: &str) -> &str {
    let ends = ["/api/tags", "/v1/models", "/api", "/v1"];
    let root = ends.iter().find_map(|end| base_url.strip_suffix(end));
    root.map_or(base_url, |root| root.trim_end_matches('/'))
}

/// Where the models for a row of the card come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Server,
    /// Only the chosen server answers live. The others must not let the person wait.
    Disk,
    Settings,
}

/// The models of a server.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Listed {
    pub(super) models: Vec<String>,
    /// Ollama gave its own list, so an empty one is the truth.
    pub(super) is_native: bool,
}

/// What the two addresses for the list of a server answered.
enum Probe {
    Listed {
        models: Vec<String>,
        /// The address that answered, and its base. `None`: the first one did.
        url: String,
        other_base: Option<String>,
    },
    Unreachable,
    /// It answered, but with something that is no list. The text is what Python says about it.
    Malformed(String),
}

/// What this process learned from the lists.
#[derive(Default)]
struct Seen {
    /// Names, in small letters, of models that draw or film.
    drawing: HashSet<String>,
    /// The host and the port of each server that let all questions wait.
    silent: HashMap<String, Instant>,
    /// For the address and the headers of an Ollama.
    ollama: HashMap<(String, Vec<Header>), OllamaAnswer>,
    refreshing: HashSet<String>,
}

#[derive(Clone)]
struct OllamaAnswer {
    at: Instant,
    /// `None`: it gave no list.
    models: Option<Vec<String>>,
}

pub(super) struct Catalog {
    file: PathBuf,
    llm: Arc<LlmClient>,
    seen: Mutex<Seen>,
}

impl Catalog {
    pub(super) fn new(home: &Path, llm: Arc<LlmClient>) -> Self {
        Self {
            file: home.join("provider_models_cache.json"),
            llm,
            seen: Mutex::default(),
        }
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `is_known_non_chat_model`
    pub(super) fn draws(&self, model: &str) -> bool {
        DRAWS.is_match(model.trim()) || self.seen().drawing.contains(&model.trim().to_lowercase())
    }

    /// The models for the card (`_discover_endpoint_models`). `None`: the ones of the settings count. `is_pinned`: the
    /// settings have a list that an Ollama cannot change.
    pub(super) async fn for_card(
        self: &Arc<Self>,
        server: &Endpoint,
        from: Source,
        is_pinned: bool,
        limit: Duration,
    ) -> Option<Listed> {
        match from {
            Source::Settings => None,
            Source::Disk => {
                let row = self.find(server).await?;
                let listed = self.known(server, &row, false, HOUR, limit)?;
                let is_usable = if listed.is_native {
                    !is_pinned
                } else {
                    !listed.models.is_empty()
                };
                is_usable.then_some(listed)
            }
            Source::Server if self.is_ollama(server).await => {
                if is_pinned {
                    return None;
                }
                let listed = self.kept(server, true, OLLAMA_LASTS, limit).await;
                if listed.is_some() {
                    return listed;
                }
                // The name of this list in the file has all the headers of the question.
                let headers = server.headers_of_ollama();
                let server = Endpoint {
                    headers,
                    ..server.clone()
                };
                self.kept(&server, false, HOUR, limit).await
            }
            Source::Server => {
                let listed = self.kept(server, false, HOUR, limit).await;
                listed.filter(|listed| !listed.models.is_empty())
            }
        }
    }

    async fn find(&self, server: &Endpoint) -> Option<Row> {
        let (file, server) = (self.file.clone(), server.clone());
        let row = spawn_blocking(move || Row::find(&file, &server)).await;
        let row = row.ok().flatten();
        row.filter(|row| !row.listed.models.is_empty() || row.listed.is_native)
    }

    /// The list on the disk, while it is not too old. One that is not new gets a successor in the background.
    fn known(
        self: &Arc<Self>,
        server: &Endpoint,
        row: &Row,
        is_native: bool,
        lasts: Duration,
        limit: Duration,
    ) -> Option<Listed> {
        if row.age >= lasts {
            if row.listed.models.is_empty() || row.age >= OLDEST {
                return None;
            }
            self.refresh(server, is_native, limit);
        }
        Some(self.for_chats(row.listed.clone()))
    }

    /// `cached_fetch_api_models`: the list on the disk if it is not old, else a new one.
    async fn kept(
        self: &Arc<Self>,
        server: &Endpoint,
        is_native: bool,
        lasts: Duration,
        limit: Duration,
    ) -> Option<Listed> {
        let row = self.find(server).await;
        let known = row
            .as_ref()
            .and_then(|row| self.known(server, row, is_native, lasts, limit));
        if known.is_some() {
            return known;
        }
        let listed = match self.ask(server, is_native, limit).await {
            Some(new) if new.is_worth_keeping() => {
                self.keep(server, new.clone()).await;
                Some(new)
            }
            // The server is away, and an old list is better than none.
            new => row
                .map(|row| row.listed)
                .filter(|old| !old.models.is_empty())
                .or(new),
        };
        listed.map(|listed| self.for_chats(listed))
    }

    fn for_chats(&self, mut listed: Listed) -> Listed {
        listed.models.retain(|model| !self.draws(model));
        listed
    }

    async fn ask(&self, server: &Endpoint, is_native: bool, limit: Duration) -> Option<Listed> {
        let models = if is_native {
            self.ollama_models(server, limit).await
        } else {
            match self.probe(server, limit).await {
                Probe::Listed { models, .. } => Some(models),
                Probe::Unreachable | Probe::Malformed(_) => None,
            }
        };
        models.map(|models| Listed { models, is_native })
    }

    /// Asks for a new list while the person already has the old one. Only one question for a server runs at a time.
    fn refresh(self: &Arc<Self>, server: &Endpoint, is_native: bool, limit: Duration) {
        let name = server.row_name();
        if !self.seen().refreshing.insert(name.clone()) {
            return;
        }
        let (catalog, server) = (Arc::clone(self), server.clone());
        // It ends with its question, and nobody waits for it.
        tokio::spawn(async move {
            let new = catalog.ask(&server, is_native, limit).await;
            if let Some(new) = new.filter(Listed::is_worth_keeping) {
                catalog.keep(&server, new).await;
            }
            catalog.seen().refreshing.remove(&name);
        });
    }

    async fn keep(&self, server: &Endpoint, listed: Listed) {
        let (file, server) = (self.file.clone(), server.clone());
        let kept = spawn_blocking(move || {
            let _lock = lock(&file)?;
            let mut rows = read(&file);
            rows.insert(server.row_name(), Row::json(&server, &listed));
            publish_private(&file, python_json(&rows).as_bytes())
        });
        if let Ok(Err(problem)) = kept.await {
            debug!(target: LOG, "provider models cache write skipped ({}): {problem}", self.file.display());
        }
    }

    /// `/model --refresh`: the next question goes to the server.
    pub(super) async fn forget(&self) {
        self.seen().ollama.clear();
        let file = self.file.clone();
        let removed = spawn_blocking(move || {
            let _lock = lock(&file)?;
            fs::remove_file(&file)
        });
        if let Ok(Err(problem)) = removed.await
            && problem.kind() != io::ErrorKind::NotFound
        {
            debug!(target: LOG, "provider models cache write skipped ({}): {problem}", self.file.display());
        }
    }

    /// Whether the server gives the names in the way of Ollama.
    pub(super) async fn is_ollama(&self, server: &Endpoint) -> bool {
        match server.may_be_ollama() {
            Certainty::Yes => true,
            Certainty::No => false,
            Certainty::IfItAnswers => {
                let models = self.ollama_models(server, LONGEST_TO_KNOW_OLLAMA);
                models.await.is_some()
            }
        }
    }

    /// `probe_ollama_local_models`
    async fn ollama_models(&self, server: &Endpoint, limit: Duration) -> Option<Vec<String>> {
        const MOST: usize = 256;
        let headers = server.headers_of_ollama();
        let name = (server.root().to_owned(), headers.clone());
        if let Some(OllamaAnswer { at, models }) = self.seen().ollama.get(&name) {
            let lasts = if models.is_some() {
                OLLAMA_LASTS
            } else {
                OLLAMA_FAILURE_LASTS
            };
            if at.elapsed() < lasts {
                return models.clone();
            }
        }
        let url = format!("{}/api/tags", server.root());
        let answer = self.llm.list(&url, &headers, limit).await;
        let models = answer.ok().as_ref().and_then(names_of_ollama);
        let mut seen = self.seen();
        if seen.ollama.len() >= MOST {
            seen.ollama.clear();
        }
        let answer = OllamaAnswer {
            at: Instant::now(),
            models: models.clone(),
        };
        seen.ollama.insert(name, answer);
        models
    }

    /// `probe_api_models`: asks the address in the settings, then the same with or without `/v1`.
    async fn probe(&self, server: &Endpoint, limit: Duration) -> Probe {
        let host = Url::parse(&server.base_url).ok().and_then(|url| {
            let port = url.port_or_known_default()?;
            Some(format!("{}:{port}", url.host_str()?))
        });
        let Some(host) = host else {
            return Probe::Unreachable;
        };
        let silent = self.seen().silent.get(&host).copied();
        if silent.is_some_and(|since| since.elapsed() < SILENCE_LASTS) {
            return Probe::Unreachable;
        }
        let other = server.other_base();
        let headers = server.all_headers();
        let mut is_silent = true;
        for (base, is_other) in [(&server.base_url, false), (&other, true)] {
            let url = format!("{base}/models");
            match self.llm.list(&url, &headers, limit).await {
                Ok(answer) => {
                    self.seen().silent.remove(&host);
                    return match self.names(&answer) {
                        Ok(models) => Probe::Listed {
                            models,
                            url,
                            other_base: is_other.then(|| base.clone()),
                        },
                        Err(problem) => Probe::Malformed(problem),
                    };
                }
                Err(Unlisted::Late) => {}
                Err(Unlisted::Failed) => is_silent = false,
            }
        }
        if is_silent {
            self.seen().silent.insert(host, Instant::now());
        }
        Probe::Unreachable
    }

    /// The names in `data`, without the models that draw or film. The errors are those of Python, which Hermes shows.
    fn names(&self, answer: &Value) -> Result<Vec<String>, String> {
        let no_get = |value: &Value| {
            let kind = python_type_name(value);
            format!("'{kind}' object has no attribute 'get'")
        };
        let answer = answer.as_object().ok_or_else(|| no_get(answer))?;
        let rows = match answer.get("data") {
            None => return Ok(Vec::new()),
            Some(Value::Array(rows)) => rows,
            // Python goes through the letters of a text and the names of an object, and none of them is a model.
            Some(Value::String(text)) if text.is_empty() => return Ok(Vec::new()),
            Some(Value::Object(rows)) if rows.is_empty() => return Ok(Vec::new()),
            Some(Value::String(_) | Value::Object(_)) => return Err(no_get(&Value::from(""))),
            Some(other) => {
                let kind = python_type_name(other);
                return Err(format!("'{kind}' object is not iterable"));
            }
        };
        let mut models = Vec::new();
        for row in rows {
            if !row.is_object() {
                return Err(no_get(row));
            }
            // A model without a name cannot be asked for.
            let Some(name) = row["id"].as_str().filter(|name| !name.is_empty()) else {
                continue;
            };
            if is_of_images(row) {
                self.seen().drawing.insert(name.trim().to_lowercase());
            } else {
                models.push(name.to_owned());
            }
        }
        Ok(models)
    }

    /// The only model of the server (`_auto_detect_local_model`). The question goes without the key.
    pub(super) async fn only_model(&self, base_url: &str) -> Option<String> {
        let base = base_url.trim_end_matches('/');
        let end = if base.ends_with("/v1") { "" } else { "/v1" };
        let url = format!("{base}{end}/models");
        let answer = self.llm.list(&url, &[], LONGEST_FOR_A_NAME).await.ok()?;
        match answer["data"].as_array()?.as_slice() {
            [model] => model["id"].as_str().filter(|name| !name.is_empty()),
            _ => None,
        }
        .map(str::to_owned)
    }

    /// Whether the server lists the model. Returns what the person should know, if anything. An error says why nobody
    /// can use the name.
    pub(super) async fn check(
        &self,
        server: &Endpoint,
        model: &str,
    ) -> Result<Option<String>, String> {
        let Some(wanted) = server.listed_name(model)? else {
            return Ok(None);
        };
        if self.is_ollama(server).await {
            return Ok(self.check_ollama(server, model).await);
        }
        let is_auto = server.name == AUTO;
        let note = match self.probe(server, LONGEST_FOR_A_NAME).await {
            Probe::Malformed(problem) => {
                return Err(format!("Could not validate `{model}`: {problem}"));
            }
            Probe::Unreachable if is_auto => Some(format!(
                "Note: could not reach the {AUTO} API to validate `{model}`. If the service isn't down, this model may \
                 not be valid."
            )),
            Probe::Unreachable => Some(format!(
                "Note: could not reach this custom endpoint's model listing at `{}/models`. `{model}` was accepted \
                 without verification — if this endpoint does not serve it, inference will fail; check the \
                 provider's model catalog or the model name.\n  If this server expects `/v1`, try base URL: `{}`",
                server.base_url,
                server.other_base()
            )),
            Probe::Listed { models, .. } if models.iter().any(|name| name == wanted) => None,
            Probe::Listed { models, .. } if is_auto => {
                return Err(format!(
                    "Model `{model}` was not found in this provider's model listing.{}",
                    similar("Similar models", model, &models)
                ));
            }
            Probe::Listed {
                models,
                url,
                other_base,
            } => {
                let similar = similar("Similar models", model, &models);
                let other = other_base.map(|base| {
                    format!(
                        "\n  Endpoint verification succeeded after trying `{base}`. Consider saving that as your \
                         base URL."
                    )
                });
                Some(format!(
                    "Note: `{model}` was not found in this custom endpoint's model listing ({url}). It may still \
                     work if the server supports hidden or aliased models.{similar}{}",
                    other.unwrap_or_default()
                ))
            }
        };
        Ok(note)
    }

    /// `_validate_ollama_native`
    async fn check_ollama(&self, server: &Endpoint, model: &str) -> Option<String> {
        let mut models = self.ollama_models(server, LONGEST_FOR_OLLAMA).await;
        if models.is_none() {
            let server = Endpoint {
                headers: server.headers_of_ollama(),
                ..server.clone()
            };
            if let Probe::Listed { models: others, .. } =
                self.probe(&server, LONGEST_FOR_A_NAME).await
            {
                models = Some(others);
            }
        }
        let Some(models) = models else {
            return Some(format!(
                "Note: could not reach this Ollama endpoint's `/api/tags` model listing to validate `{model}`. ferrmes \
                 will save the model name, but local Ollama model discovery could not verify it."
            ));
        };
        if models.iter().any(|name| name == model) {
            return None;
        }
        let empty = if models.is_empty() {
            " No models are currently listed by `/api/tags`."
        } else {
            ""
        };
        let similar = similar("Similar local Ollama models", model, &models);
        Some(format!(
            "Note: `{model}` was not found in this Ollama endpoint's `/api/tags` model listing.{empty} It may still \
             work if the server supports hidden or aliased models.{similar}"
        ))
    }
}

impl Listed {
    fn is_worth_keeping(&self) -> bool {
        self.is_native || !self.models.is_empty()
    }
}

fn similar(title: &str, model: &str, models: &[String]) -> String {
    let models = models.iter().map(String::as_str);
    let found = close_matches(model, models, 3, 0.5);
    if found.is_empty() {
        return String::new();
    }
    let found: Vec<_> = found.iter().map(|name| format!("`{name}`")).collect();
    format!("\n  {title}: {}", found.join(", "))
}

/// `_parse_ollama_tags`. `None`: this is not the form of Ollama.
fn names_of_ollama(answer: &Value) -> Option<Vec<String>> {
    let rows = answer.get("models")?.as_array()?;
    let mut models: Vec<String> = Vec::new();
    for row in rows {
        let row = row.as_object()?;
        let name = |key: &str| row.get(key)?.as_str().filter(|name| !name.is_empty());
        let name = name("model").or_else(|| name("name"));
        let name = name.unwrap_or_default().trim();
        if !name.is_empty() && !models.iter().any(|known| known == name) {
            models.push(name.to_owned());
        }
    }
    (rows.is_empty() || !models.is_empty()).then_some(models)
}

/// `catalog_item_is_generation`
fn is_of_images(row: &Value) -> bool {
    const KINDS: [&str; 8] = [
        "image",
        "image_generation",
        "image-generation",
        "image-gen",
        "video",
        "video_generation",
        "video-generation",
        "video-gen",
    ];
    let small = |value: &Value| value.as_str().map(|text| text.trim().to_lowercase());
    let is_kind = |value: &Value| small(value).is_some_and(|kind| KINDS.contains(&&*kind));
    let has_kind = |tags: &Value| tags.as_array().is_some_and(|tags| tags.iter().any(is_kind));
    let gives_only_images = |outputs: &Value| {
        let outputs = outputs.as_array().into_iter().flatten();
        let outputs: Vec<_> = outputs.filter_map(small).collect();
        let has = |names: [&str; 2]| outputs.iter().any(|name| names.contains(&&**name));
        has(["image", "video"]) && !has(["text", "chat"])
    };
    let capabilities = &row["capabilities"];
    row["id"]
        .as_str()
        .is_some_and(|id| DRAWS.is_match(id.trim()))
        || is_kind(&capabilities["type"])
        || has_kind(&capabilities["tags"])
        || is_kind(&row["type"])
        || has_kind(&row["tags"])
        || gives_only_images(&row["architecture"]["output_modalities"])
        || has_kind(&row["metadata"]["tags"])
}

/// One list in the file.
struct Row {
    listed: Listed,
    age: Duration,
}

impl Row {
    /// `None`: the file has no list of this server for this key. The read can wait for the disk.
    fn find(file: &Path, server: &Endpoint) -> Option<Self> {
        let rows = read(file);
        let row = rows.get(&server.row_name())?;
        let is_same = row["fp"].as_str() == Some(&server.fingerprint());
        let at = Duration::try_from_secs_f64(row["at"].as_f64()?).ok()?;
        let models = row["models"].as_array().filter(|_| is_same)?.iter();
        Some(Self {
            listed: Listed {
                models: models
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                is_native: row["native_catalog"] == true,
            },
            // A clock that went back makes no list old.
            age: now().saturating_sub(at),
        })
    }

    fn json(server: &Endpoint, listed: &Listed) -> Value {
        json!({
            "fp": server.fingerprint(), "at": now().as_secs_f64(), "models": listed.models,
            "native_catalog": listed.is_native,
        })
    }
}

fn now() -> Duration {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.unwrap_or_default()
}

/// The file is only a copy, so one that nobody can read is an empty one.
fn read(file: &Path) -> Map<String, Value> {
    let text = fs::read_to_string(file).unwrap_or_default();
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    serde_json::from_str(text).unwrap_or_default()
}

/// Keeps other programs of this home away from the file while it changes.
fn lock(file: &Path) -> io::Result<File> {
    let mut name = file.as_os_str().to_os_string();
    name.push(".lock");
    let lock = File::options().create(true).append(true).open(name)?;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::WouldBlock) if start.elapsed() < LONGEST_LOCK => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return Err(io::ErrorKind::TimedOut.into()),
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    use axum::{Router, routing::get};
    use tokio::net::TcpListener;

    use super::*;

    const DAY: Duration = Duration::from_hours(24);

    struct Kit {
        _folder: tempfile::TempDir,
        catalog: Arc<Catalog>,
        server: Endpoint,
    }

    impl Kit {
        /// The server listens, and it says nothing yet.
        async fn new() -> (Self, TcpListener) {
            let folder = tempfile::tempdir().unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let kit = Self {
                catalog: Arc::new(Catalog::new(
                    folder.path(),
                    Arc::new(LlmClient::new().unwrap()),
                )),
                _folder: folder,
                server: Endpoint {
                    name: "custom".to_owned(),
                    base_url: format!("http://{}/v1", listener.local_addr().unwrap()),
                    key: Some("test-key".to_owned()),
                    headers: Vec::new(),
                    api_mode: None,
                    ollama: Ollama::default(),
                },
            };
            (kit, listener)
        }

        /// The list that Hermes kept for this server. `8ac303a806579f7d` is its fingerprint of the key `test-key`.
        fn has_a_list_of(&self, age: Duration) {
            let at = now().checked_sub(age).unwrap().as_secs_f64();
            let row = json!({"fp": "8ac303a806579f7d", "at": at, "models": ["old", "flux"],
                "native_catalog": false});
            let name = format!("custom:{}#8ac303a806579f7d", self.server.base_url);
            fs::write(&self.catalog.file, json!({name: row}).to_string()).unwrap();
        }

        /// The names on the card, with a space between them.
        async fn models(&self) -> Option<String> {
            let listed =
                self.catalog
                    .for_card(&self.server, Source::Server, false, LONGEST_FOR_A_CARD);
            let listed = listed.await?;
            Some(listed.models.join(" "))
        }
    }

    fn serve_new(listener: TcpListener) {
        let router = Router::new().route(
            "/v1/models",
            get(|| async { r#"{"data": [{"id": "new"}]}"# }),
        );
        tokio::spawn(async move { axum::serve(listener, router).await });
    }

    /// `cached_fetch_api_models` in Hermes: the person gets an old list at once, and a later card has the new one.
    #[tokio::test]
    async fn an_old_list_shows_until_the_new_one_is_there() {
        let (kit, listener) = Kit::new().await;
        kit.has_a_list_of(6 * DAY);
        assert_eq!(kit.models().await.as_deref(), Some("old"));
        serve_new(listener);
        let new = async {
            while kit.models().await.as_deref() != Some("new") {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(30), new)
            .await
            .unwrap();
    }

    /// `cached_fetch_api_models`: after seven days the list counts only when the server is away.
    #[tokio::test]
    async fn a_list_of_last_week_is_only_for_a_server_that_is_away() {
        let (kit, listener) = Kit::new().await;
        kit.has_a_list_of(8 * DAY);
        serve_new(listener);
        assert_eq!(kit.models().await.as_deref(), Some("new"));
        let (kit, listener) = Kit::new().await;
        kit.has_a_list_of(8 * DAY);
        drop(listener);
        assert_eq!(kit.models().await.as_deref(), Some("old"));
    }

    /// `probe_api_models`: after a silence on both addresses, the next card does not wait for this server.
    #[tokio::test]
    async fn a_silent_server_is_not_asked_again_at_once() {
        let (kit, listener) = Kit::new().await;
        let asked = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&asked);
        tokio::spawn(async move {
            let mut open = Vec::new();
            while let Ok((connection, _)) = listener.accept().await {
                count.fetch_add(1, Relaxed);
                open.push(connection);
            }
        });
        for _ in 0..2 {
            assert_eq!(kit.models().await, None);
            assert_eq!(asked.load(Relaxed), 2);
        }
    }
}
