//! The API server: programs chat with the agent over HTTP, in the forms of `OpenAI` and in the ones of Hermes.
//!
//! `ferrmes-channels` has the listener, which checks each caller. This folder answers the requests. Ported from
//! `gateway/platforms/api_server*.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

mod chat;
mod entry;
mod facts;
mod follow;
mod jobs;
mod model;
mod removed;
mod reply;
mod request;
mod response_store;
mod response_stream;
mod responses;
mod run_keys;
mod run_table;
mod runs;
mod session_chat;
mod sessions;
mod turns;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::Ordering::SeqCst},
    time::Duration,
};

use async_trait::async_trait;
use axum::response::Response;
use ferrmes_channels::{
    ApiCall, ApiProfile, ApiReservation, ApiRoute, ApiRuntime, ApiServer, ApiServerSettings,
    ApiWork, Channel, api_broken, is_live_profile,
};
use serde_json::Value;

use reply::Refused;
use run_table::Runs;
pub(in crate::gateway) use turns::ApiTurns;

use super::{
    Gateway,
    chat_apps::{LiveProfile, Port},
    home::named_profile,
    ownership::PlatformChange,
};

const LOG: &str = "gateway.platforms.api_server";
const NAME: &str = "api_server";

/// The largest number of characters in the name of a chat or a conversation (`_MAX_SESSION_HEADER_LEN`).
const LONGEST_NAME: usize = 256;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the connection keeps. The gateway owns the connection, so the connection must not own the gateway.
struct Door {
    port: Arc<Port>,
    live: Arc<LiveProfile>,
    settings: Arc<ApiServerSettings>,
    name: String,
    home: PathBuf,
    runs: Arc<Runs>,
}

/// The API server with its gateway, for one request or one turn.
pub(in crate::gateway) struct Api {
    gateway: Arc<Gateway>,
    live: Arc<LiveProfile>,
    settings: Arc<ApiServerSettings>,
    runs: Arc<Runs>,
}

/// A new connection with the settings of now.
pub(super) fn channel(live: &Arc<LiveProfile>, port: Arc<Port>) -> Arc<dyn Channel> {
    let gateway = port.gateway();
    let home = gateway.as_ref().map(|gateway| &gateway.home);
    let name = home.map_or_else(String::new, |home| home.name().to_owned());
    let settings =
        ApiServerSettings::read(&live.profile().extra, |name| live.variable(name), &name)
            .with_gateway_config(&live.now().choices.settings);
    let door = Arc::new(Door {
        port,
        live: Arc::clone(live),
        settings: Arc::new(settings.clone()),
        name,
        home: home.map_or_else(PathBuf::new, |home| home.path().to_owned()),
        runs: Arc::default(),
    });
    if let Some(gateway) = &gateway {
        gateway.api.use_door(&door);
    }
    Arc::new(ApiServer::new(settings, door))
}

impl Door {
    /// `None`: the gateway has ended.
    fn api(&self) -> Option<Arc<Api>> {
        Some(Arc::new(Api {
            gateway: self.port.gateway()?,
            live: Arc::clone(&self.live),
            settings: Arc::clone(&self.settings),
            runs: Arc::clone(&self.runs),
        }))
    }
}

/// `_resolve_gateway_model`: the usual model of the settings.
fn usual_model(settings: &Value) -> String {
    let model = &settings["model"];
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    match model {
        Value::String(name) => name.clone(),
        section => match text(&section["default"]) {
            name if name.is_empty() => text(&section["model"]),
            name => name,
        },
    }
}

#[async_trait]
impl ApiRuntime for Door {
    fn gateway(&self) -> &dyn ferrmes_channels::Gateway {
        &*self.port
    }

    /// Only the profile of this gateway. Chats of more than one profile are not built yet.
    fn served_profile(&self, name: &str) -> Result<Option<ApiProfile>, String> {
        Ok((name == self.name.to_lowercase()).then(|| ApiProfile {
            home: self.home.clone(),
            model: usual_model(&self.live.now().choices.settings),
            key: None,
            config_unavailable: false,
        }))
    }

    fn hermes_profile_exists(&self) -> bool {
        let root = named_profile(&self.home).map_or(&*self.home, |(root, _)| root);
        is_live_profile(&root.join("profiles"), "hermes")
    }

    fn gateway_state_file(&self) -> PathBuf {
        self.home.join("gateway_state.json")
    }

    fn work(&self) -> ApiWork {
        let gateway = self.port.gateway();
        gateway.map_or_else(ApiWork::default, |gateway| gateway.api.work())
    }

    fn publish_api_metrics(&self, metrics: Value) {
        let Some(gateway) = self.port.gateway() else {
            return;
        };
        let change = PlatformChange {
            state: "connected",
            metrics: Some(metrics),
            ..PlatformChange::default()
        };
        gateway.ownership.set_platform(NAME, &change);
        gateway.turns_changed.notify_one();
    }

    async fn answer(&self, call: ApiCall) -> Response {
        let Some(api) = self.api() else {
            return reply::draining();
        };
        api.answer(call)
            .await
            .unwrap_or_else(Refused::into_response)
    }
}

/// An accepted request for the agent. It counts as work until its turn has begun (`_admit_api_agent_request`).
struct Place(Arc<Gateway>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.api.pending.fetch_sub(1, SeqCst);
        self.0.turns_changed.notify_one();
    }
}

impl Api {
    async fn answer(self: &Arc<Self>, call: ApiCall) -> Result<Response, Refused> {
        // Only a room gives out such a grant, and ferrmes has no rooms yet.
        if call.has_room_grant {
            return Err(self.wrong_room_grant());
        }
        match call.route.clone() {
            ApiRoute::Models => Ok(self.models()),
            ApiRoute::ModelOptions => self.model_options(call).await,
            ApiRoute::Capabilities => Ok(self.capabilities().await),
            ApiRoute::Skills => Ok(facts::skills()),
            ApiRoute::Toolsets => self.toolsets().await,
            ApiRoute::ListSessions => self.list_sessions(call).await,
            ApiRoute::CreateSession => self.create_session(call).await,
            ApiRoute::GetSession(id) => self.get_session(&id).await,
            ApiRoute::ChangeSession(id) => self.change_session(&id, call).await,
            ApiRoute::DeleteSession(id) => self.delete_session(&id).await,
            ApiRoute::SessionMessages(id) => self.session_messages(&id, call).await,
            ApiRoute::SessionMessage { session, message } => {
                self.session_message(&session, &message).await
            }
            ApiRoute::ForkSession(id) => self.fork_session(&id, call).await,
            ApiRoute::SessionChat(id) => self.session_chat(&id, call).await,
            ApiRoute::SessionChatStream(id) => self.session_chat_stream(&id, call).await,
            ApiRoute::SessionModel(id) => self.fix_session_model(&id, call).await,
            ApiRoute::ChatCompletions => self.chat_completions(call).await,
            ApiRoute::CreateResponse => self.create_response(call).await,
            ApiRoute::GetResponse(id) => self.get_response(&id).await,
            ApiRoute::DeleteResponse(id) => self.delete_response(&id).await,
            ApiRoute::PlatformEvents(name) => Err(self.platform_event(&name)),
            ApiRoute::RunJob(_) if self.gateway.drain.is_cancelled() => {
                Err(reply::draining().into())
            }
            ApiRoute::Jobs | ApiRoute::Job(_) | ApiRoute::RunJob(_) => Ok(jobs::no_jobs()),
            ApiRoute::StartRun => self.start_run(call).await,
            ApiRoute::GetRun(id) => self.get_run(&id, call).await,
            ApiRoute::RunEvents(id) => self.run_events(&id, call).await,
            ApiRoute::RunApproval(id) => self.answer_run(&id, call, "approval").await,
            ApiRoute::RunClarify(id) => self.answer_run(&id, call, "clarify").await,
            ApiRoute::SteerRun(id) => self.steer_run(&id, call).await,
            ApiRoute::ResolveUnknownRun(id) => self.resolve_unknown_run(&id, call).await,
            ApiRoute::StopRun(id) => self.stop_run(&id, call).await,
            ApiRoute::InviteRoomMember => Err(self.invite_room_member(call).await),
            ApiRoute::RoomCapabilities | ApiRoute::CloseRoomRun => Err(self.wrong_room_grant()),
            ApiRoute::RefreshRoomGrant => Err(self.refresh_room_grant(call).await),
            ApiRoute::RevokeRoomGrant => Err(self.revoke_room_grant(call).await),
        }
    }

    /// Takes a request for the agent in, unless the gateway stops.
    fn take_place(&self) -> Result<Place, Refused> {
        if self.gateway.drain.is_cancelled() {
            return Err(reply::draining().into());
        }
        self.turns().pending.fetch_add(1, SeqCst);
        Ok(Place(Arc::clone(&self.gateway)))
    }

    /// Refuses a request that has its place while too many others run.
    fn check_limit(call: &ApiCall) -> Result<(), Refused> {
        let limited = call
            .server
            .concurrency_limited_response(ApiReservation::Active);
        match limited {
            Some(refused) => Err(refused.into()),
            None => Ok(()),
        }
    }

    /// A turn that hears nothing for so long ends.
    fn longest_silence(&self) -> Option<Duration> {
        self.gateway.patience.longest_silence
    }
}

/// What aiohttp answers when a handler breaks.
fn crash() -> Refused {
    api_broken(None).into()
}

/// The same with the reason for the log.
fn crash_by(reason: impl Into<String>) -> Refused {
    api_broken(Some(reason.into())).into()
}

/// A header that the handler saves or looks up. One with bytes that are no text breaks the handler.
fn saved_header(call: &ApiCall, name: &str) -> Result<String, Refused> {
    call.unsaved_header(name, "")
        .map_or_else(|| Ok(call.header(name)), |problem| Err(crash_by(problem)))
}
