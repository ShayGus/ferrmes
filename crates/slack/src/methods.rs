//! The methods of `AsyncWebClient` that Hermes calls, by their names in Python.

use serde_json::Value;

use crate::{
    client::{Answer, Call, Client, Named, Verb, text_of},
    error::{Error, Kind},
    upload,
};

/// How a method gives its arguments to Slack.
#[derive(Clone, Copy)]
enum How {
    Get,
    Post,
    /// As JSON, without the arguments that have no value.
    Json,
    /// As JSON, with all arguments.
    WholeJson,
}

/// The name in Python and in the docs of Slack.
const METHODS: &[(&str, &str, How)] = &[
    (
        "agents_sessions_rename",
        "agents.sessions.rename",
        How::Json,
    ),
    (
        "agents_sessions_setStatus",
        "agents.sessions.setStatus",
        How::Json,
    ),
    (
        "assistant_threads_setStatus",
        "assistant.threads.setStatus",
        How::Json,
    ),
    (
        "assistant_threads_setSuggestedPrompts",
        "assistant.threads.setSuggestedPrompts",
        How::WholeJson,
    ),
    (
        "assistant_threads_setTitle",
        "assistant.threads.setTitle",
        How::Post,
    ),
    ("auth_test", "auth.test", How::Post),
    ("chat_appendStream", "chat.appendStream", How::Json),
    ("chat_delete", "chat.delete", How::Post),
    ("chat_postEphemeral", "chat.postEphemeral", How::Json),
    ("chat_postMessage", "chat.postMessage", How::Json),
    ("chat_startStream", "chat.startStream", How::Json),
    ("chat_stopStream", "chat.stopStream", How::Json),
    ("chat_update", "chat.update", How::Json),
    ("conversations_history", "conversations.history", How::Get),
    ("conversations_info", "conversations.info", How::Get),
    ("conversations_list", "conversations.list", How::Get),
    ("conversations_open", "conversations.open", How::Post),
    ("conversations_replies", "conversations.replies", How::Get),
    ("files_info", "files.info", How::Get),
    ("reactions_add", "reactions.add", How::Post),
    ("reactions_remove", "reactions.remove", How::Post),
    ("users_conversations", "users.conversations", How::Get),
    ("users_info", "users.info", How::Get),
    ("users_list", "users.list", How::Get),
    ("views_open", "views.open", How::Json),
];

/// Slack takes these lists as one text with commas.
const LISTS: [&str; 3] = ["file_ids", "types", "users"];

/// Whether the Python client has a method with this name.
pub(crate) fn is_known(name: &str) -> bool {
    ["apps_connections_open", "files_upload_v2"].contains(&name)
        || METHODS.iter().any(|(python, ..)| *python == name)
}

pub(crate) async fn call(client: &Client, name: &str, mut named: Named) -> Result<Answer, Error> {
    match name {
        "apps_connections_open" => {
            if let Some(token) = named.shift_remove("app_token") {
                named.insert("token".to_owned(), token);
            }
            let call = Call::with_params("apps.connections.open", Verb::Post, named);
            return client.api_call(call).await;
        }
        "files_upload_v2" => return upload::files(client, named).await,
        _ => {}
    }
    let Some(&(_, method, how)) = METHODS.iter().find(|(python, ..)| *python == name) else {
        let text = format!("'AsyncWebClient' object has no attribute '{name}'");
        return Err(Error::new(Kind::NoDictionary, text));
    };
    for list in LISTS {
        if let Some(value) = named.get_mut(list)
            && let Value::Array(items) = value
        {
            *value = items
                .iter()
                .map(text_of)
                .collect::<Vec<_>>()
                .join(",")
                .into();
        }
    }
    let call = match how {
        How::Get => Call::with_params(method, Verb::Get, named),
        How::Post => Call::with_params(method, Verb::Post, named),
        How::Json => {
            named.retain(|_, value| !value.is_null());
            Call::with_json(method, named)
        }
        How::WholeJson => Call::with_json(method, named),
    };
    client.api_call(call).await
}
