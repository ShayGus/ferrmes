//! The model that a person chose for one conversation, with its server and its key.
//!
//! The rules are from `gateway/run_agent_cache.py`, `gateway/run_turn_prepare.py` and `gateway/slash_commands_model.py`
//! of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use serde_json::{Map, Value};
use tracing::info;

use super::{
    chats::{self, Place, Wanted},
    talk::Talk,
};
use crate::gateway::{
    Gateway,
    config::{ApiKey, Route},
};

/// The server of a `base_url` without a name.
pub(super) const CUSTOM: &str = "custom";

/// It counts whole. The settings can name another server later, and the conversation stays on this one.
#[derive(Clone)]
pub(super) struct Own {
    pub(super) model: String,
    /// As the person or the settings say it. Empty: they name none.
    pub(super) provider: String,
    pub(super) base_url: Option<String>,
    /// `None`: each turn uses the one that belongs to the server then.
    pub(super) key: Option<ApiKey>,
    /// What the settings of the server added to each request at the time of the choice.
    pub(super) body: Map<String, Value>,
}

impl Own {
    fn from_saved(saved: Wanted) -> Option<Self> {
        Some(Self {
            model: saved.model?,
            provider: saved.provider.unwrap_or_default(),
            base_url: saved.base_url,
            key: None,
            body: Map::new(),
        })
    }

    /// The model server for the next turn.
    pub(super) async fn route(&self, gateway: &Gateway) -> Result<Route, String> {
        let (Some(base_url), Some(key)) = (&self.base_url, &self.key) else {
            return self.route_of_settings(gateway).await;
        };
        let config = gateway.read_settings().await;
        let config = config.map_err(|error| error.to_string())?;
        let is_unnamed = self.provider.eq_ignore_ascii_case(CUSTOM);
        let key = match key {
            key if !key.is_unknown() => key.clone(),
            _ if is_unnamed => config.key_at(base_url),
            _ => return self.route_of_settings(gateway).await,
        };
        let body = self.body.clone();
        let route = config.route_kept(&self.model, &self.provider, base_url, key, body);
        route.map_err(|error| error.to_string())
    }

    /// The chat then uses the name of the choice, and not `custom`.
    async fn route_of_settings(&self, gateway: &Gateway) -> Result<Route, String> {
        let filled = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
        let wanted = Wanted {
            model: Some(self.model.clone()),
            provider: filled(&self.provider),
            base_url: self.base_url.clone(),
        };
        let mut route = chats::route_for(gateway, &wanted).await?;
        if let Some(provider) = wanted.provider {
            route.provider = provider.trim().to_lowercase();
        }
        Ok(route)
    }
}

/// The choice in memory (`model_override` and `one_turn_restore`). `state.db` has only the one that stays, and never its
/// key.
#[derive(Default)]
pub(super) struct Choices {
    now: Option<Own>,
    /// What comes back after the next turn.
    after_turn: Option<Before>,
}

struct Before(Option<Own>);

impl Choices {
    pub(super) fn is_empty(&self) -> bool {
        self.now.is_none() && self.after_turn.is_none()
    }

    pub(super) fn now(&self) -> Option<&Own> {
        self.now.as_ref()
    }

    pub(super) fn put(&mut self, own: Own) {
        self.now = Some(own);
    }

    /// The model is for the next turn only. After more than one of them, the oldest `before` comes back.
    pub(super) fn comes_back(&mut self, before: Option<Own>) {
        self.after_turn.get_or_insert(Before(before));
    }

    pub(super) fn stays(&mut self) {
        self.after_turn = None;
    }

    pub(super) fn is_for_one_turn(&self) -> bool {
        self.after_turn.is_some()
    }

    /// The turn has its model, so the next one gets the older one again.
    pub(super) fn end_turn(&mut self) {
        if let Some(Before(own)) = self.after_turn.take() {
            self.now = own;
        }
    }

    /// The settings count again.
    pub(super) fn take(&mut self) -> Option<Own> {
        self.after_turn = None;
        self.now.take()
    }

    /// The settings have the model now.
    pub(super) fn drop_now(&mut self) {
        self.now = None;
    }
}

/// The choice of the person. After a restart, it comes from `state.db` (`_rehydrate_session_model_override`).
pub(super) async fn recall(
    gateway: &Gateway,
    talk: &Talk,
    place: &Place,
    entry: &Value,
) -> Option<Own> {
    let own = talk.choices().now().cloned();
    if own.is_some() {
        return own;
    }
    let mut own = Own::from_saved(Wanted::of_chat(entry)?)?;
    if !own.provider.is_empty()
        && let Ok(route) = own.route_of_settings(gateway).await
    {
        own.base_url.get_or_insert(route.base_url);
        own.key = Some(route.key);
        own.body = route.extras.body;
    }
    info!(
        target: "gateway.run",
        "Rehydrated persisted /model override for session={}: model={} provider={}",
        place.route, own.model, own.provider
    );
    talk.choices().put(own.clone());
    Some(own)
}
