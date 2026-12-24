//! A terminal keeps a chat as a file, and reads the lines of a chat again.

use chrono::Local;
use serde_json::{Value, json};

use super::{
    super::step::{Step, each, is_a, new, refusal},
    Params, authorize, bound, chat_id, check_names, checkpoints, in_thread, secrets,
};
use crate::gateway::rules::{HermesError, Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_tui_ops:handlers", |call| {
        let client = Live::argument(&call, "connection");
        let all = [
            ("session.save", SAVE),
            ("session.export", EXPORT),
            ("reload.env", secrets::RELOAD),
            ("delegation.pause", secrets::PAUSE),
            (
                "session.context_breakdown",
                "gateway.session_tui_reads:context_breakdown",
            ),
            ("session.history", HISTORY),
        ];
        let mut all = bound(&client, &all);
        for kind in checkpoints::KINDS {
            let args = (client.other(checkpoints::ROLLBACK), &client);
            let one = new("functools:partial", args, json!({"kind": kind}));
            all[format!("rollback.{kind}")] = one;
        }
        Ok(all)
    }),
    function!(HOME, |call| {
        profile_home(&Live::argument(&call, "authority")).await
    }),
    function!("gateway.session_tui_ops:_live_ref", |call| {
        let request = Request {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
        };
        let fields = Live::argument(&call, "fields");
        let capability: String = call.get("capability")?;
        let check = async {
            let fields: Vec<String> = fields.function("builtins:list", [&fields]).await?;
            let fields: Vec<_> = fields.iter().map(String::as_str).collect();
            request.live(&fields, &capability).await
        };
        check.await.map(|live| json!(live))
    }),
    function!(SAVE, |call| {
        let request = Request {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
        };
        request.save().await
    })
    .in_step(),
    function!(WRITE, |call| {
        let authority = Live::argument(&call, "authority");
        write(&authority, call.get("target")?).await
    }),
    function!(EXPORT, |call| {
        let request = Request {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
        };
        request.export().await
    })
    .in_step(),
    function!(RENDER, |call| {
        let authority = Live::argument(&call, "authority");
        let format: String = call.get("fmt")?;
        let hides_secrets: bool = call.get("redact")?;
        render(&authority, &call.get("target")?, &format, hides_secrets).await
    }),
    function!(HISTORY, |call| {
        let request = Request {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
        };
        request.lines().await
    })
    .in_step(),
    function!(READ, |call| {
        let authority = Live::argument(&call, "authority");
        read(&authority, call.get("target")?).await
    }),
];

const HOME: &str = "gateway.session_tui_ops:_profile_home";
const SAVE: &str = "gateway.session_tui_ops:save_session";
const WRITE: &str = "gateway.session_tui_ops:save_session.<locals>.write";
const EXPORT: &str = "gateway.session_tui_ops:export_session";
const RENDER: &str = "gateway.session_tui_ops:export_session.<locals>.render";
const HISTORY: &str = "gateway.session_tui_ops:session_history";
const READ: &str = "gateway.session_tui_ops:session_history.<locals>.read";

/// The folder of the profile, as a path of Python. A test has a profile without a folder.
pub(super) async fn profile_home(authority: &Live<'_>) -> Step<Value> {
    let profile: Value = authority.field("profile_id").await?;
    let home: String = authority.function("builtins:str", [profile]).await?;
    let folder = std::path::Path::new(&home);
    let is_folder = async {
        let found = tokio::fs::metadata(folder).await;
        found.is_ok_and(|found| found.is_dir())
    };
    if folder.is_absolute() && is_folder.await {
        return Ok(new("pathlib:Path", [home], json!({})));
    }
    let home = authority.other("hermes_constants:get_hermes_home");
    Ok(json!(home.part_of("", ()).await?))
}

/// The storage of the chats of this profile.
pub(super) async fn store<'a>(authority: &Live<'a>) -> Step<Live<'a>> {
    let store = authority.other("gateway.session_persistence:authority_persistence");
    store.part_of("", [authority]).await
}

/// The messages of a chat in the form that a model gets, as a list in Python.
pub(super) async fn messages<'a>(
    store: &Live<'a>,
    target: &Value,
    wanted: Value,
) -> Step<Live<'a>> {
    let wanted = new(
        "persistence.conversation.messages:ConversationRequest",
        (),
        wanted,
    );
    let read = "messages.read_conversation";
    let rows = store.part_of(read, (target, wanted)).await?;
    let form = store.other("operator:methodcaller");
    let form = form.part_of("", ["as_openai_message"]).await?;
    each(&form, rows).await
}

/// A request of a client for one of its chats.
pub(super) struct Request<'a> {
    pub(super) client: Live<'a>,
    pub(super) chat: Live<'a>,
    pub(super) params: Params,
}

impl<'a> Request<'a> {
    /// The open chat. A request with another parameter than these is refused, and also a client without the right.
    pub(super) async fn live(&self, names: &[&str], capability: &str) -> Step<Live<'a>> {
        check_names(&self.params, names)?;
        let id = chat_id(&self.chat).await?;
        authorize(&self.client, &self.chat, &self.params, capability).await?;
        let sessions = "authority.sessions.__getitem__";
        self.client.part_of(sessions, [id]).await
    }

    /// The id under which the storage has the newest part of the chat.
    pub(super) async fn target(&self) -> Step<Value> {
        let target = "gateway.session_ancillary:physical_target";
        let authority = self.client.part("authority").await?;
        self.client.function(target, (authority, &self.chat)).await
    }

    async fn save(&self) -> Step<Value> {
        self.live(&["session_id", "profile"], "session:read")
            .await?;
        let authority = self.client.part("authority").await?;
        let known = json!({"authority": authority, "target": self.target().await?});
        let write = self.client.callback(WRITE, known, &[]).await?;
        in_thread(&self.client, [write]).await
    }

    async fn export(&self) -> Step<Value> {
        let names = ["session_id", "profile", "format", "redact"];
        self.live(&names, "session:read").await?;
        let format = self.params.get("format").cloned();
        let format = format.unwrap_or_else(|| "json".into());
        let hides_secrets = self.params.get("redact").cloned();
        let hides_secrets = hides_secrets.unwrap_or_else(|| false.into());
        if !format.is_string() || !hides_secrets.is_boolean() {
            return Err(refusal("invalid_params"));
        }
        let client = &self.client;
        let clean = "hermes_cli.session_export:normalize_save_format";
        let format: Value = match client.function(clean, [format]).await {
            Err(error) if is_a(client, &error, &["builtins:ValueError"]).await? => {
                return Err(refusal("invalid_params"));
            }
            format => format?,
        };
        let target = self.target().await?;
        let known = json!({
            "authority": client.part("authority").await?, "target": target, "fmt": format, "redact": hides_secrets,
        });
        let render = client.callback(RENDER, known, &[]).await?;
        let content: Value = in_thread(client, [render]).await?;
        let name = "hermes_cli.session_export:default_save_filename";
        let name: Value = client.function(name, (target, &format)).await?;
        Ok(json!({"format": format, "filename": name, "content": content}))
    }

    /// All lines of the chat as a client shows them, also those from before a summary.
    async fn lines(&self) -> Step<Value> {
        self.live(&["session_id", "profile"], "session:read")
            .await?;
        let authority = self.client.part("authority").await?;
        // Not in the other thread, because it can change the open chat.
        let target = "gateway.session_local_recovery:transcript_target";
        let target: Value = self
            .client
            .function(target, (&authority, &self.chat))
            .await?;
        let known = json!({"authority": authority, "target": target});
        let read = self.client.callback(READ, known, &[]).await?;
        in_thread(&self.client, [read]).await
    }
}

/// The text of the file that a person gets.
async fn render(
    authority: &Live<'_>,
    target: &Value,
    format: &str,
    hides_secrets: bool,
) -> Step<Value> {
    let store = store(authority).await?;
    let load = authority.other("hermes_cli.session_export:load_save_snapshot");
    let named = json!({"persistence": store});
    let content = match load.make_named("", (&store, target, format), named).await {
        Err(error)
            if is_a(
                authority,
                &error,
                &["persistence.core.errors:ExportTooLarge"],
            )
            .await? =>
        {
            return Err(refusal("export_too_large").because(&error));
        }
        content => content?,
    };
    let mut content = match content {
        Some(content) if content.is_true().await? => content,
        _ => return Err(refusal("not_found")),
    };
    if hides_secrets {
        let hide = "hermes_cli.session_export_md:redact_session_data";
        content = authority.other(hide).part_of("", [content]).await?;
    }
    let render = "hermes_cli.session_export:render_session_for_save";
    authority.function(render, (content, format)).await
}

/// Writes the chat into the folder of the profile, and gives the name of the file.
async fn write(authority: &Live<'_>, target: Value) -> Step<Value> {
    let text = render(authority, &target, "json", false).await?;
    let Some(text) = text.as_str() else {
        let error = "the text of the chat has a sign that a file cannot have";
        return Err(HermesError::new("builtins:ValueError", error));
    };
    let home = profile_home(authority).await?;
    let home: String = authority.function("builtins:str", [home]).await?;
    let folder = std::path::Path::new(&home).join("sessions/saved");
    let name = Local::now().format("hermes_conversation_%Y%m%d_%H%M%S.json");
    let file = folder.join(name.to_string());
    let made = async {
        tokio::fs::create_dir_all(&folder).await?;
        tokio::fs::write(&file, text).await
    };
    if let Err(error) = made.await {
        return Err(refusal("storage_unavailable").because(&HermesError::os(&error)));
    }
    Ok(json!({"file": file.to_string_lossy()}))
}

async fn read(authority: &Live<'_>, target: Value) -> Step<Value> {
    let store = store(authority).await?;
    let wanted = json!({"include_lineage": true, "include_row_ids": true});
    let rows = messages(&store, &target, wanted).await?;
    let count = rows.length().await?;
    let profile: Value = authority.field("profile_id").await?;
    let show = authority.other("gateway.session_controls:display_projection");
    let rows = show.part_of("", (rows, profile)).await?;
    Ok(json!({"count": count, "messages": rows}))
}

/// Whether the value counts as given, as with `value is not None`.
pub(super) fn given<'a>(params: &'a Params, name: &str) -> Option<&'a Value> {
    params.get(name).filter(|value| !value.is_null())
}

/// Whether Python takes the text for true.
pub(super) fn filled(params: &Params, name: &str) -> Option<String> {
    let text = params.get(name).filter(|value| is_true(value))?;
    text.as_str().map(str::to_owned)
}
