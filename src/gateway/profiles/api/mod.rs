//! The HTTP interface: other programs use the agent as they use `OpenAI`. It is `gateway/platforms/api_server*.py` of
//! Hermes.

mod answer_turn;
mod database;
mod repeats;

pub(super) mod agent_setup;
pub(super) mod agent_turn;
pub(super) mod answers;
pub(super) mod bot_chat;
pub(super) mod cache;
pub(super) mod chat;
pub(super) mod choice;
pub(super) mod completion_stream;
pub(super) mod completions;
pub(super) mod content;
pub(super) mod door;
pub(super) mod events;
pub(super) mod health;
pub(super) mod identity;
pub(super) mod jobs;
pub(super) mod listener;
pub(super) mod media;
pub(super) mod messages;
pub(super) mod options;
pub(super) mod platform_events;
pub(super) mod prefix;
pub(super) mod reply;
pub(super) mod requests;
pub(super) mod response_stream;
pub(super) mod responses;
pub(super) mod results;
pub(super) mod room_dispatch;
pub(super) mod room_grants;
pub(super) mod run_admissions;
pub(super) mod run_control;
pub(super) mod run_events;
pub(super) mod run_keys;
pub(super) mod run_state;
pub(super) mod run_table;
pub(super) mod run_work;
pub(super) mod runs;
pub(super) mod session_stream;
pub(super) mod sessions;
pub(super) mod status;
pub(super) mod stores;
pub(super) mod turn;
