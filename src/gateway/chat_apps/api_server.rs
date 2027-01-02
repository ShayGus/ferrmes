//! What the gateway does for the API server and for no chat app: programs start its turns over HTTP.
//!
//! Ported from `_api_server` in `gateway/config_env.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::Arc;

use ferrmes_channels::{Channel, FileCache, Platform, usable_api_key};
use serde_json::Value;

use super::{
    app::{App, NoChannel},
    config::{AppProfile, Warned},
    display::Shown,
    live::LiveProfile,
    port::Port,
    variables::Variables,
};
use crate::gateway::api_server;

pub(crate) struct ApiServer;

impl App for ApiServer {
    fn platform(&self) -> Platform {
        Platform::ApiServer
    }

    /// It has none: a message that answers nobody has no request to go to.
    fn home_variable(&self) -> &'static str {
        ""
    }

    fn shown(&self) -> Shown {
        // `tool_preview_length` is 0: the request gets the whole call.
        Shown {
            preview: 0,
            ..Shown::HIGH
        }
    }

    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, warned: &Warned) {
        let Some(key) = variables
            .filled("API_SERVER_KEY")
            .filter(|key| usable_api_key(key))
        else {
            return;
        };
        profile.turn_on(self, "API_SERVER_KEY", warned);
        let mut put = |name: &str, value: Option<Value>| {
            if let Some(value) = value {
                profile.extra.insert(name.to_owned(), value);
            }
        };
        put("key", Some(key.into()));
        let origins = variables
            .filled("API_SERVER_CORS_ORIGINS")
            .unwrap_or_default();
        let origins = origins.split(',').map(super::strip);
        let origins: Vec<_> = origins.filter(|origin| !origin.is_empty()).collect();
        put(
            "cors_origins",
            (!origins.is_empty()).then(|| origins.into()),
        );
        let port = variables.filled("API_SERVER_PORT");
        let port = port.and_then(|port| super::strip(port).parse::<i64>().ok());
        put("port", port.map(Value::from));
        put("host", variables.filled("API_SERVER_HOST").map(Value::from));
        let name = variables.filled("API_SERVER_MODEL_NAME");
        put("model_name", name.map(Value::from));
    }

    fn can_connect(&self, profile: &AppProfile) -> bool {
        let key = profile.extra.get("key").and_then(Value::as_str);
        key.is_some_and(usable_api_key)
    }

    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<Port>,
        _files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        Ok(api_server::channel(live, gateway))
    }

    fn is_for_people(&self) -> bool {
        false
    }

    fn has_own_queue(&self) -> bool {
        true
    }
}
