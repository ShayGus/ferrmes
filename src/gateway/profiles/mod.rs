//! More than one profile in one gateway, the HTTP interface and the webhooks.

mod api;
mod headers;
mod http;
mod regex;
mod secrets;
mod webhook;

use super::rules::Rule;

pub(super) const RULES: &[&[Rule]] = &[
    api::answers::RULES,
    api::chat::RULES,
    api::choice::RULES,
    api::completion_stream::RULES,
    api::completions::RULES,
    api::content::RULES,
    api::door::RULES,
    api::events::RULES,
    api::identity::RULES,
    api::jobs::RULES,
    api::media::RULES,
    api::messages::RULES,
    api::options::RULES,
    api::prefix::RULES,
    api::reply::RULES,
    api::requests::RULES,
    api::response_stream::RULES,
    api::responses::RULES,
    api::results::RULES,
    api::room_dispatch::RULES,
    api::room_grants::RULES,
    api::run_admissions::RULES,
    api::run_control::RULES,
    api::run_events::RULES,
    api::run_keys::RULES,
    api::run_state::RULES,
    api::runs::RULES,
    api::sessions::RULES,
    api::status::RULES,
    api::turn::RULES,
    webhook::batch::RULES,
    webhook::coalesce::RULES,
    webhook::delivery::RULES,
    webhook::filters::RULES,
    webhook::identity::RULES,
    webhook::mcp::RULES,
    webhook::replay::RULES,
    webhook::request::RULES,
    webhook::routes::RULES,
    webhook::signature::RULES,
    webhook::template::RULES,
];
