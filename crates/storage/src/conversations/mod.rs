//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.
//!
//! From: persistence.conversation.* persistence.sqlite.conversation.*

#![allow(
    unused_assignments,
    unused_parens,
    unused_variables,
    reason = "a script writes these files, line by line from Python"
)]

mod conversation_lineage;
mod conversation_messages;
mod conversation_search;
mod conversation_sessions;
mod conversation_usage;
mod sqlite_conversation_errors;
mod sqlite_conversation_lineage;
mod sqlite_conversation_messages;
mod sqlite_conversation_search;
mod sqlite_conversation_sessions;
mod sqlite_conversation_store_api_content;
mod sqlite_conversation_store_compaction_display;
mod sqlite_conversation_store_compression;
mod sqlite_conversation_store_core;
mod sqlite_conversation_store_coverage;
mod sqlite_conversation_store_detached_results;
mod sqlite_conversation_store_display_writes;
mod sqlite_conversation_store_gateway;
mod sqlite_conversation_store_identity;
mod sqlite_conversation_store_legacy_display;
mod sqlite_conversation_store_legacy_refusal;
mod sqlite_conversation_store_lineage_tail;
mod sqlite_conversation_store_local;
mod sqlite_conversation_store_local_lineage;
mod sqlite_conversation_store_local_migration;
mod sqlite_conversation_store_media;
mod sqlite_conversation_store_messages;
mod sqlite_conversation_store_messages_sql;
mod sqlite_conversation_store_model_config;
mod sqlite_conversation_store_mutation_transcript;
mod sqlite_conversation_store_portability;
mod sqlite_conversation_store_prompt_refresh;
mod sqlite_conversation_store_prune_rewrite;
mod sqlite_conversation_store_replayed_user;
mod sqlite_conversation_store_reply_delivery;
mod sqlite_conversation_store_retirement;
mod sqlite_conversation_store_rewind;
mod sqlite_conversation_store_rules;
mod sqlite_conversation_store_search;
mod sqlite_conversation_store_session_list;
mod sqlite_conversation_store_sessions;
mod sqlite_conversation_store_sql_common;
mod sqlite_conversation_store_stored_reads;
mod sqlite_conversation_store_telegram;
mod sqlite_conversation_store_terminal;
mod sqlite_conversation_store_timeline;
mod sqlite_conversation_store_titles;
mod sqlite_conversation_store_todo;
mod sqlite_conversation_store_tool_preview;
mod sqlite_conversation_store_transcript_paging;
mod sqlite_conversation_store_transcript_repair;
mod sqlite_conversation_store_uid_carry;
mod sqlite_conversation_store_uid_projection;
mod sqlite_conversation_store_usage;
mod sqlite_conversation_store_worker_lifecycle;
mod sqlite_conversation_store_write_guards;
mod sqlite_conversation_usage;
mod sqlite_conversation_usage_analytics;

use ferrmes_objects::Names;

/// All names of this folder.
pub static NAMES: &[Names] = &[
    conversation_lineage::NAMES,
    conversation_messages::NAMES,
    conversation_search::NAMES,
    conversation_sessions::NAMES,
    conversation_usage::NAMES,
    sqlite_conversation_errors::NAMES,
    sqlite_conversation_lineage::NAMES,
    sqlite_conversation_messages::NAMES,
    sqlite_conversation_search::NAMES,
    sqlite_conversation_sessions::NAMES,
    sqlite_conversation_store_api_content::NAMES,
    sqlite_conversation_store_compaction_display::NAMES,
    sqlite_conversation_store_compression::NAMES,
    sqlite_conversation_store_core::NAMES,
    sqlite_conversation_store_coverage::NAMES,
    sqlite_conversation_store_detached_results::NAMES,
    sqlite_conversation_store_display_writes::NAMES,
    sqlite_conversation_store_gateway::NAMES,
    sqlite_conversation_store_identity::NAMES,
    sqlite_conversation_store_legacy_display::NAMES,
    sqlite_conversation_store_legacy_refusal::NAMES,
    sqlite_conversation_store_lineage_tail::NAMES,
    sqlite_conversation_store_local::NAMES,
    sqlite_conversation_store_local_lineage::NAMES,
    sqlite_conversation_store_local_migration::NAMES,
    sqlite_conversation_store_media::NAMES,
    sqlite_conversation_store_messages::NAMES,
    sqlite_conversation_store_messages_sql::NAMES,
    sqlite_conversation_store_model_config::NAMES,
    sqlite_conversation_store_mutation_transcript::NAMES,
    sqlite_conversation_store_portability::NAMES,
    sqlite_conversation_store_prompt_refresh::NAMES,
    sqlite_conversation_store_prune_rewrite::NAMES,
    sqlite_conversation_store_replayed_user::NAMES,
    sqlite_conversation_store_reply_delivery::NAMES,
    sqlite_conversation_store_retirement::NAMES,
    sqlite_conversation_store_rewind::NAMES,
    sqlite_conversation_store_rules::NAMES,
    sqlite_conversation_store_search::NAMES,
    sqlite_conversation_store_session_list::NAMES,
    sqlite_conversation_store_sessions::NAMES,
    sqlite_conversation_store_sql_common::NAMES,
    sqlite_conversation_store_stored_reads::NAMES,
    sqlite_conversation_store_telegram::NAMES,
    sqlite_conversation_store_terminal::NAMES,
    sqlite_conversation_store_timeline::NAMES,
    sqlite_conversation_store_titles::NAMES,
    sqlite_conversation_store_todo::NAMES,
    sqlite_conversation_store_tool_preview::NAMES,
    sqlite_conversation_store_transcript_paging::NAMES,
    sqlite_conversation_store_transcript_repair::NAMES,
    sqlite_conversation_store_uid_carry::NAMES,
    sqlite_conversation_store_uid_projection::NAMES,
    sqlite_conversation_store_usage::NAMES,
    sqlite_conversation_store_worker_lifecycle::NAMES,
    sqlite_conversation_store_write_guards::NAMES,
    sqlite_conversation_usage::NAMES,
    sqlite_conversation_usage_analytics::NAMES,
];
