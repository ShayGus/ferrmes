//! What the API server of Hermes offers for parts that ferrmes does not have: timed jobs, rooms, and the events of a
//! chat app over HTTP. A caller gets the answer of a Hermes without them.
//!
//! Ported from `gateway/platforms/api_server.py` and `api_server_room_grants.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use axum::{http::StatusCode, response::Response};
use ferrmes_channels::{ApiCall, api_json};
use serde_json::json;

use super::{
    Api,
    reply::{Kind, Refused},
};
use crate::gateway::text::strip;

/// What an invitation has to say about its room (`_ROOM_IDENTITY_FIELDS`).
const ROOM: [&str; 5] = [
    "room_id",
    "home_install_id",
    "authority_gateway_id",
    "authority_epoch",
    "member_id",
];
const ALSO_IN_AN_INVITATION: [&str; 3] = ["grant_id", "ttl_seconds", "status_ttl_seconds"];

/// The answer of a Hermes that is installed without its timed jobs (`_check_jobs_available`).
pub(super) fn no_jobs() -> Response {
    let problem = json!({"error": "Cron module not available"});
    api_json(StatusCode::NOT_IMPLEMENTED, &problem)
}

impl Api {
    /// No chat app of ferrmes takes its events over HTTP (`_handle_platform_event`).
    pub(super) fn platform_event(&self, name: &str) -> Refused {
        let name = strip(name).to_lowercase().replace('-', "_");
        let is_letter = |letter: u8| matches!(letter, b'a'..=b'z' | b'0'..=b'9' | b'_');
        if name.is_empty() || !name.bytes().all(is_letter) {
            return self.bad_request("Invalid platform name", "invalid_platform");
        }
        let (message, code) = if self.gateway.platforms().contains(&name.as_str()) {
            (
                "Platform adapter does not support HTTP events",
                "platform_http_events_unsupported",
            )
        } else {
            ("Platform adapter is not connected", "platform_unavailable")
        };
        self.refuse(StatusCode::SERVICE_UNAVAILABLE, message, Kind::code(code))
    }

    /// Hermes would let the room in here. ferrmes has no rooms yet.
    pub(super) async fn invite_room_member(&self, mut call: ApiCall) -> Refused {
        let body = match self.read_object(&mut call).await {
            Ok(body) => body,
            Err(refused) => return refused,
        };
        let is_known = |name: &String| {
            ROOM.contains(&name.as_str()) || ALSO_IN_AN_INVITATION.contains(&name.as_str())
        };
        let message =
            if body.keys().all(is_known) && ROOM.iter().all(|name| body.contains_key(*name)) {
                "This gateway has no rooms."
            } else {
                "Invitation is missing required room authority fields."
            };
        self.bad_request(message, "invalid_room_invitation")
    }

    /// No grant is valid, because nobody can get one (`_room_grant_error_response`).
    pub(super) fn wrong_room_grant(&self) -> Refused {
        let kind = Kind {
            group: "gateway_auth_error",
            ..Kind::code("invalid_room_grant")
        };
        let message = "Room authorization is invalid or expired.";
        self.refuse(StatusCode::UNAUTHORIZED, message, kind)
    }

    pub(super) async fn refresh_room_grant(&self, mut call: ApiCall) -> Refused {
        match self.read_object(&mut call).await {
            Err(refused) => refused,
            Ok(body) if body.keys().any(|name| name != "ttl_seconds") => self.bad_request(
                "Grant refresh accepts only ttl_seconds.",
                "invalid_room_grant_refresh",
            ),
            Ok(_) => self.wrong_room_grant(),
        }
    }

    pub(super) async fn revoke_room_grant(&self, mut call: ApiCall) -> Refused {
        match self.read_object(&mut call).await {
            Err(refused) => refused,
            Ok(body) if !body.is_empty() => self.bad_request(
                "Grant revoke accepts no fields.",
                "invalid_room_grant_revoke",
            ),
            Ok(_) => self.wrong_room_grant(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule of `TestCronUnavailable` in `tests/gateway/test_api_server_jobs.py` of Hermes.
    #[tokio::test]
    async fn a_server_without_timed_jobs_says_so() {
        let (head, body) = no_jobs().into_parts();
        assert_eq!(head.status, 501);
        let body = axum::body::to_bytes(body, 1024).await.unwrap();
        assert_eq!(body, r#"{"error": "Cron module not available"}"#);
    }
}
