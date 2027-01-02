//! The routes of `_http_route_table` in `gateway/platforms/api_server.py`, except health.

use std::borrow::Cow;

use axum::http::Method;
use percent_encoding::percent_decode_str;

/// One route, with the names that are in its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiRoute {
    Models,
    ModelOptions,
    Capabilities,
    Skills,
    Toolsets,
    ListSessions,
    CreateSession,
    GetSession(String),
    ChangeSession(String),
    DeleteSession(String),
    SessionMessages(String),
    SessionMessage { session: String, message: String },
    ForkSession(String),
    SessionChat(String),
    SessionChatStream(String),
    SessionModel(String),
    ChatCompletions,
    CreateResponse,
    GetResponse(String),
    DeleteResponse(String),
    PlatformEvents(String),
    Jobs,
    Job(String),
    RunJob(String),
    StartRun,
    GetRun(String),
    RunEvents(String),
    RunApproval(String),
    RunClarify(String),
    SteerRun(String),
    ResolveUnknownRun(String),
    StopRun(String),
    InviteRoomMember,
    RoomCapabilities,
    RefreshRoomGrant,
    RevokeRoomGrant,
    CloseRoomRun,
}

/// Who checks that the caller may use a route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    /// The caller needs the key of the API server.
    Key,
    /// A member of a room shows its grant in place of the key.
    KeyOrGrant,
    /// The route has its own proof of who calls.
    Own,
}

impl ApiRoute {
    pub(super) fn entry(&self) -> Entry {
        match self {
            Self::StartRun
            | Self::GetRun(_)
            | Self::RunEvents(_)
            | Self::RunApproval(_)
            | Self::RunClarify(_)
            | Self::ResolveUnknownRun(_)
            | Self::StopRun(_) => Entry::KeyOrGrant,
            Self::PlatformEvents(_)
            | Self::RoomCapabilities
            | Self::RefreshRoomGrant
            | Self::RevokeRoomGrant
            | Self::CloseRoomRun => Entry::Own,
            _ => Entry::Key,
        }
    }
}

/// The routes of one path, by method. Empty if there is no such path.
pub(super) fn find(path: &str) -> Vec<(Method, ApiRoute)> {
    let Some(path) = path.strip_prefix('/') else {
        return Vec::new();
    };
    let parts: Vec<Cow<'_, str>> = path
        .split('/')
        .map(|part| {
            percent_decode_str(part)
                .decode_utf8()
                .unwrap_or(Cow::Borrowed(part))
        })
        .collect();
    let parts: Vec<&str> = parts.iter().map(AsRef::as_ref).collect();
    // aiohttp: `[^{}/]+`, before the decoding of a slash.
    let is_name = |part: &str| !part.is_empty() && !part.contains(['{', '}']);
    let (get, post) = (
        |route| vec![(Method::GET, route)],
        |route| vec![(Method::POST, route)],
    );
    match *parts.as_slice() {
        ["v1", "models"] => get(ApiRoute::Models),
        ["api", "model", "options"] => get(ApiRoute::ModelOptions),
        ["v1", "capabilities"] => get(ApiRoute::Capabilities),
        ["v1", "skills"] => get(ApiRoute::Skills),
        ["v1", "toolsets"] => get(ApiRoute::Toolsets),
        ["api", "sessions"] => vec![
            (Method::GET, ApiRoute::ListSessions),
            (Method::POST, ApiRoute::CreateSession),
        ],
        ["api", "sessions", id] if is_name(id) => vec![
            (Method::DELETE, ApiRoute::DeleteSession(id.to_owned())),
            (Method::GET, ApiRoute::GetSession(id.to_owned())),
            (Method::PATCH, ApiRoute::ChangeSession(id.to_owned())),
        ],
        ["api", "sessions", id, "messages"] if is_name(id) => {
            get(ApiRoute::SessionMessages(id.to_owned()))
        }
        ["api", "sessions", id, "messages", message] if is_name(id) && is_name(message) => {
            get(ApiRoute::SessionMessage {
                session: id.to_owned(),
                message: message.to_owned(),
            })
        }
        ["api", "sessions", id, "fork"] if is_name(id) => {
            post(ApiRoute::ForkSession(id.to_owned()))
        }
        ["api", "sessions", id, "chat"] if is_name(id) => {
            post(ApiRoute::SessionChat(id.to_owned()))
        }
        ["api", "sessions", id, "chat", "stream"] if is_name(id) => {
            post(ApiRoute::SessionChatStream(id.to_owned()))
        }
        ["api", "sessions", id, "model"] if is_name(id) => {
            post(ApiRoute::SessionModel(id.to_owned()))
        }
        ["v1", "chat", "completions"] => post(ApiRoute::ChatCompletions),
        ["v1", "responses"] => post(ApiRoute::CreateResponse),
        ["v1", "responses", id] if is_name(id) => vec![
            (Method::DELETE, ApiRoute::DeleteResponse(id.to_owned())),
            (Method::GET, ApiRoute::GetResponse(id.to_owned())),
        ],
        ["api", "platforms", platform, "events"] if is_name(platform) => {
            post(ApiRoute::PlatformEvents(platform.to_owned()))
        }
        ["api", "jobs"] => vec![
            (Method::GET, ApiRoute::Jobs),
            (Method::POST, ApiRoute::Jobs),
        ],
        ["api", "jobs", id] if is_name(id) => [Method::DELETE, Method::GET, Method::PATCH]
            .map(|method| (method, ApiRoute::Job(id.to_owned())))
            .to_vec(),
        ["api", "jobs", id, "pause" | "resume"] if is_name(id) => {
            post(ApiRoute::Job(id.to_owned()))
        }
        ["api", "jobs", id, "run"] if is_name(id) => post(ApiRoute::RunJob(id.to_owned())),
        ["v1", "room-members", "invitations"] => post(ApiRoute::InviteRoomMember),
        ["v1", "room-members", "capabilities"] => get(ApiRoute::RoomCapabilities),
        ["v1", "room-members", "grants", "refresh"] => post(ApiRoute::RefreshRoomGrant),
        ["v1", "room-members", "grants", "revoke"] => post(ApiRoute::RevokeRoomGrant),
        ["v1", "room-members", "runs", "close"] => post(ApiRoute::CloseRoomRun),
        ["v1", "runs"] => post(ApiRoute::StartRun),
        ["v1", "runs", id] if is_name(id) => get(ApiRoute::GetRun(id.to_owned())),
        ["v1", "runs", id, "events"] if is_name(id) => get(ApiRoute::RunEvents(id.to_owned())),
        ["v1", "runs", id, step] if is_name(id) => match step {
            "approval" => post(ApiRoute::RunApproval(id.to_owned())),
            "clarify" => post(ApiRoute::RunClarify(id.to_owned())),
            "steer" => post(ApiRoute::SteerRun(id.to_owned())),
            "resolve-unknown" => post(ApiRoute::ResolveUnknownRun(id.to_owned())),
            "stop" => post(ApiRoute::StopRun(id.to_owned())),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}
