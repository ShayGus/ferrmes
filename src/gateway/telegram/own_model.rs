//! The model that a person chose for one conversation, with its server and its key.
//!
//! The rules are from `gateway/run_agent_cache.py`, `gateway/run_turn_prepare.py` and `gateway/slash_commands_model.py`
//! of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use serde_json::Value;
use tracing::info;

use super::{chats::Place, rooms::Room, talk::Talk};
use crate::gateway::{
    Gateway,
    config::{ApiKey, Route, RouteError},
};

/// The only provider that ferrmes has: the server of a `base_url`.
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
    let saved = &entry["model_override"];
    let text = |name: &str| {
        let text = saved[name].as_str().filter(|text| !text.is_empty());
        text.map(str::to_owned)
    };
    let mut own = Own {
        model: text("model")?,
        provider: text("provider").unwrap_or_default(),
        base_url: text("base_url"),
        key: None,
    };
    if let Ok(route) = route_to(gateway, &own).await {
        own.base_url.get_or_insert(route.base_url);
        own.key = Some(route.key);
    }
    info!(
        target: "gateway.run",
        "Rehydrated persisted /model override for session={}: model={} provider={}",
        place.route, own.model, own.provider
    );
    talk.choices().put(own.clone());
    Some(own)
}

/// The model server for the next turn.
pub(super) async fn route_of(
    gateway: &Gateway,
    own: Option<&Own>,
    room: &Room,
) -> Result<Route, String> {
    if let Some(own) = own {
        return route_to(gateway, own).await;
    }
    let (model, provider) = (room.model.as_deref(), room.provider.as_deref());
    super::chats::route_for(gateway, model, provider).await
}

async fn route_to(gateway: &Gateway, own: &Own) -> Result<Route, String> {
    if !["", CUSTOM, "auto"].contains(&&*own.provider) {
        return Err(RouteError::Provider(own.provider.clone()).to_string());
    }
    let config = gateway.read_settings().await;
    let config = config.map_err(|error| error.to_string())?;
    let (_, usual) = config.usual();
    let route = match own.base_url.as_deref().or(usual) {
        Some(address) => config.route_to(&own.model, address, own.key.clone()),
        None => config.route(Some(&own.model)),
    };
    route.map_err(|error| error.to_string())
}
