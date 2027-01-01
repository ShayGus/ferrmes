//! What a program can learn about this API server: its models, its tools and its routes.
//!
//! Ported from `gateway/platforms/api_server.py` and `hermes_cli/inventory.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use axum::{http::StatusCode, response::Response};
use chrono::Utc;
use ferrmes_channels::{ApiCall, api_json};
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;

use super::{
    Api,
    reply::{Kind, Refused},
    request::is_on,
    run_keys::RETENTION_SECONDS,
};
use crate::gateway::{
    catalog::LONGEST_FOR_A_NAME,
    chat_apps::{Asks, servers_with_models},
    config::Current,
    plugins::live_settings,
    servers::names,
};

/// The public servers in the order of their rows (`CANONICAL_PROVIDERS`). A server of the settings can have such a name.
const PUBLIC: [&str; 49] = [
    "nous",
    "fireworks",
    "openrouter",
    "novita",
    "lmstudio",
    "anthropic",
    "openai-codex",
    "openai-api",
    "alibaba",
    "xai-oauth",
    "xiaomi",
    "tencent-tokenhub",
    "tencent-tokenplan",
    "nvidia",
    "huggingface",
    "vertex",
    "deepseek",
    "xai",
    "zai",
    "kimi-coding",
    "kimi-coding-cn",
    "stepfun",
    "minimax",
    "minimax-oauth",
    "minimax-cn",
    "ollama-cloud",
    "arcee",
    "gmi",
    "kilocode",
    "opencode-zen",
    "opencode-go",
    "bedrock",
    "azure-foundry",
    "ai-gateway",
    "qwen-oauth",
    "actual",
    "alibaba-cn",
    "alibaba-token-plan",
    "alibaba-token-plan-cn",
    "alibaba-coding-plan",
    "alibaba-coding-plan-cn",
    "commandcode",
    "commandcode-anthropic",
    "custom",
    "deepinfra",
    "meta-ai",
    "nebius-token-factory",
    "router",
    "upstage",
];

/// `_ENDPOINTS`: the name of each route, its method and its path.
const ROUTES: [(&str, &str, &str); 25] = [
    ("health", "GET", "/health"),
    ("health_detailed", "GET", "/health/detailed"),
    ("models", "GET", "/v1/models"),
    ("model_options", "GET", "/api/model/options"),
    ("chat_completions", "POST", "/v1/chat/completions"),
    ("responses", "POST", "/v1/responses"),
    ("runs", "POST", "/v1/runs"),
    ("run_status", "GET", "/v1/runs/{run_id}"),
    ("run_events", "GET", "/v1/runs/{run_id}/events"),
    ("run_approval", "POST", "/v1/runs/{run_id}/approval"),
    ("run_steer", "POST", "/v1/runs/{run_id}/steer"),
    (
        "run_unknown_resolution",
        "POST",
        "/v1/runs/{run_id}/resolve-unknown",
    ),
    ("run_stop", "POST", "/v1/runs/{run_id}/stop"),
    ("skills", "GET", "/v1/skills"),
    ("toolsets", "GET", "/v1/toolsets"),
    ("sessions", "GET", "/api/sessions"),
    ("session_create", "POST", "/api/sessions"),
    ("session", "GET", "/api/sessions/{session_id}"),
    ("session_update", "PATCH", "/api/sessions/{session_id}"),
    ("session_delete", "DELETE", "/api/sessions/{session_id}"),
    (
        "session_messages",
        "GET",
        "/api/sessions/{session_id}/messages",
    ),
    ("session_fork", "POST", "/api/sessions/{session_id}/fork"),
    ("session_chat", "POST", "/api/sessions/{session_id}/chat"),
    (
        "session_chat_stream",
        "POST",
        "/api/sessions/{session_id}/chat/stream",
    ),
    (
        "session_model_lock",
        "POST",
        "/api/sessions/{session_id}/model",
    ),
];

/// ferrmes has no skills yet, so it answers as a Hermes without one.
pub(super) fn skills() -> Response {
    api_json(StatusCode::OK, &json!({"object": "list", "data": []}))
}

impl Api {
    /// The own name, and each other name of the settings (`_handle_models`).
    pub(super) fn models(&self) -> Response {
        let own = self.own_name();
        let created = Utc::now().timestamp();
        let model = |id: &str, root: &str, parent: Option<&str>| {
            json!({
                "id": id, "object": "model", "created": created, "owned_by": "hermes",
                "permission": [], "root": root, "parent": parent,
            })
        };
        let routes = self.settings.model_routes().iter();
        let others = routes
            .filter(|(alias, _)| *alias != own)
            .map(|(alias, route)| model(alias, &route.model, Some(own)));
        let models: Vec<_> = [model(own, own, None)].into_iter().chain(others).collect();
        api_json(StatusCode::OK, &json!({"object": "list", "data": models}))
    }

    /// `_handle_capabilities`
    pub(super) async fn capabilities(&self) -> Response {
        let routes = ROUTES
            .map(|(name, method, path)| (name.to_owned(), json!({"method": method, "path": path})));
        let endpoints = Map::from_iter(routes);
        let facts = json!({
            "object": "hermes.api_server.capabilities",
            "platform": "hermes-agent",
            "model": self.own_name(),
            "auth": {"type": "bearer", "required": self.settings.has_key()},
            "runtime": {
                "mode": "server_agent",
                "tool_execution": "server",
                "split_runtime": false,
                "description": "The API server creates a server-side Hermes AIAgent; tools execute on the API-server \
                    host unless a future explicit split-runtime mode is enabled.",
            },
            "features": {
                "chat_completions": true,
                "chat_completions_streaming": true,
                "responses_api": true,
                "responses_streaming": true,
                "run_submission": true,
                "runs_idempotency": {
                    "supported": true,
                    "durable": self.keeps_run_keys().await,
                    "retention_seconds": RETENTION_SECONDS,
                },
                "run_status": true,
                "run_events_sse": true,
                "run_stop": true,
                "run_steer": true,
                "run_approval_response": true,
                "tool_progress_events": true,
                "approval_events": true,
                "session_resources": true,
                "model_options": true,
                "session_chat": true,
                "session_chat_streaming": true,
                "session_fork": true,
                "session_model_lock": true,
                "reasoning_streaming": true,
                "admin_config_rw": false,
                "jobs_admin": false,
                "memory_write_api": false,
                "skills_api": true,
                "audio_api": false,
                "realtime_voice": false,
                "session_continuity_header": "X-Hermes-Session-Id",
                "session_key_header": "X-Hermes-Session-Key",
                "run_unknown_resolution": true,
                "cors": self.settings.lets_browsers_in(),
            },
            "endpoints": endpoints,
        });
        api_json(StatusCode::OK, &facts)
    }

    /// The groups of tools, and which ones a chat over this server gets (`_handle_toolsets`).
    pub(super) async fn toolsets(&self) -> Result<Response, Refused> {
        let gateway = self.gateway.clone();
        let groups = spawn_blocking(move || {
            let settings = live_settings().all(gateway.home.path()).to_json();
            gateway.agent.toolsets_on(super::NAME, &settings)
        });
        let Ok(groups) = groups.await else {
            let kind = Kind {
                group: super::reply::SERVER_ERROR,
                ..Kind::default()
            };
            return Err(self.refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to enumerate toolsets",
                kind,
            ));
        };
        let list = json!({"object": "list", "platform": super::NAME, "data": groups});
        Ok(api_json(StatusCode::OK, &list))
    }

    /// The servers of the settings with their models, as the model picker of Hermes has them
    /// (`build_model_options_payload`). The public servers, which ferrmes cannot use yet, are missing.
    pub(super) async fn model_options(&self, call: ApiCall) -> Result<Response, Refused> {
        let refreshes = call.query("refresh");
        let refreshes = refreshes.is_some_and(|word| is_on(&word.into(), false));
        let Ok(config) = self.gateway.read_settings().await else {
            return Err(self.refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list model options.",
                Kind::code("model_options_failed"),
            ));
        };
        if refreshes {
            self.gateway.catalog.forget().await;
        }
        let Chosen {
            model,
            provider,
            base_url,
        } = Chosen::of(&live_settings().all(self.gateway.home.path()).to_json());
        let current = Current {
            provider: &provider,
            base_url: &base_url,
            model: &model,
        };
        let asks = Asks {
            all: refreshes,
            limit: LONGEST_FOR_A_NAME,
        };
        let mut rows = servers_with_models(&self.gateway, &config, &current, asks).await;
        // Hermes sorts the public names before the others, and keeps the order of the others.
        rows.sort_by_key(|row| {
            let place = PUBLIC.iter().position(|name| *name == row.offer.slug);
            place.unwrap_or(PUBLIC.len())
        });
        let providers: Vec<_> = rows
            .into_iter()
            .map(|mut row| {
                // Hermes describes each model before it leaves out the names with a space.
                let about = row.offer.models.iter().map(|model| {
                    // ferrmes cannot ask for a fast answer, and Hermes knows nothing about the thoughts of these models.
                    (model.clone(), json!({"fast": false, "reasoning": true}))
                });
                let about: Map<String, Value> = about.collect();
                row.offer.drop_refused_names();
                let offer = row.offer;
                let source = if offer.slug == "custom" {
                    "model-config"
                } else {
                    "user-config"
                };
                json!({
                    "slug": offer.slug,
                    "name": offer.name,
                    "is_current": offer.is_current,
                    "is_user_defined": true,
                    "models": offer.models,
                    "total_models": offer.models.len(),
                    "source": source,
                    "api_url": offer.base_url,
                    "native_catalog_empty": row.is_empty_ollama,
                    "authenticated": true,
                    "capabilities": about,
                    "featured_models": [],
                    "aliases": names(&offer.name, Some(&offer.slug)),
                })
            })
            .collect();
        let options = json!({"providers": providers, "model": model, "provider": provider});
        Ok(api_json(StatusCode::OK, &options))
    }
}

/// The model of the settings (`load_picker_context`).
struct Chosen {
    model: String,
    provider: String,
    base_url: String,
}

impl Chosen {
    fn of(settings: &Value) -> Self {
        let text = |value: Option<&Value>| match value {
            Some(Value::String(text)) => text.clone(),
            Some(number @ Value::Number(_)) => number.to_string(),
            _ => String::new(),
        };
        match &settings["model"] {
            Value::Object(model) => Self {
                model: text(model.get("default").or_else(|| model.get("name"))),
                provider: text(model.get("provider")).trim().to_owned(),
                base_url: text(model.get("base_url")),
            },
            model => Self {
                model: text(Some(model)),
                provider: String::new(),
                base_url: String::new(),
            },
        }
    }
}
