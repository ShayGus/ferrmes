//! A file that a client attaches to a chat. The gateway keeps a copy where the turn of the chat can read it.

use std::path::Path;

use serde_json::{Value, json};
use tokio::task;

use super::{Opened, chat_of, in_thread, opened, own, policy_of};
use crate::gateway::{
    busy::Step,
    commands::step::{is_a, refusal},
    delivery::objects::shown,
    files::resolve,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Plain, is_true},
    },
};

const STAGE: &str = "gateway.session_ancillary:attach_file.<locals>.stage";
const FIELDS: [&str; 6] = [
    "session_id",
    "profile",
    "path",
    "data_url",
    "name",
    "staged_upload",
];
const REFUSED: &str = "persistence.core.errors:AuthorityRefusal";

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_ancillary:attach_file",
        |call, params: Plain| async {
            let connection = Live::argument(call, "connection");
            check(&params.0)?;
            let chat = chat_of(&connection.given("ref")).await?;
            if !connection
                .call::<bool>("subscriptions.__contains__", [&chat])
                .await?
            {
                let fields: Value = own(&connection, "SUBSCRIPTION_REQUIRED").field("").await?;
                let fields = fields.as_object().cloned().unwrap_or_default();
                let error = refusal("permission_denied");
                return Err(fields
                    .into_iter()
                    .fold(error, |error, (name, value)| error.with(&name, value)));
            }
            let chat = opened(&connection, "session:submit").await?;
            if let Some(upload) = params
                .0
                .get("staged_upload")
                .filter(|upload| !upload.is_null())
            {
                let home = upload.get("profile_home");
                let may = own(&connection, "_reachable_upload_home");
                if !may.call::<bool>("", (&connection, home)).await? {
                    return Err(refusal("permission_denied"));
                }
            }
            attach(&connection, &chat).await
        }
    ),
    inner!(STAGE, |call, params: Plain| async {
        let session = Live::argument(call, "session");
        let owner = session.given("authority");
        if !call.get::<bool>("has_policy").unwrap_or_default() {
            let is_closed = "tools.session_search_tool:_cross_profile_reads_confined";
            if owner.function(is_closed, [Value::Null]).await? {
                let home: String = owner.field("profile_id").await?;
                session
                    .put("", "attachment_own_home", HermesPath { path: home.into() })
                    .await?;
            }
        }
        let text = |name: &str| params.0.get(name).cloned().unwrap_or_else(|| json!(""));
        if let Some(upload) = params
            .0
            .get("staged_upload")
            .filter(|upload| !upload.is_null())
        {
            // Only the receipt of the upload counts, and not a path next to it.
            let stage = "tui_gateway.server:_stage_browser_file_attachment";
            return owner
                .made_by(stage, (&session, Plain(upload.clone()), text("name")))
                .await;
        }
        let named =
            json!({"raw_path": text("path"), "data_url": text("data_url"), "name": text("name")});
        owner
            .other("tui_gateway.server:_stage_session_file_attachment")
            .make_named("", [&session], named)
            .await
    }),
    flow!(
        "gateway.session_ancillary:_messaging_attachment_cwd",
        |call| async {
            let owner = Live::argument(call, "authority");
            workspace(&owner, Live::optional(call, "source")).await
        }
    ),
    flow!(
        "gateway.session_ancillary:_reachable_upload_home",
        |call, raw_home: Value| async {
            let connection = Live::argument(call, "connection");
            let Some(wanted) = raw_home.as_str().filter(|home| !home.is_empty()) else {
                return Ok(false);
            };
            let mut homes: Vec<String> = vec![connection.field("authority.profile_id").await?];
            if connection.is_on("host_scoped").await?
                && let Some(gateway) = connection.child("authority.runner").await?
                && let Some(others) = gateway.child("session_authorities").await?
            {
                let others = connection
                    .other("builtins:list")
                    .part_of("", [others])
                    .await?;
                for other in others.items().await? {
                    homes.push(other.field("profile_id").await?);
                }
            }
            let wanted = wanted.to_owned();
            let is_known = task::spawn_blocking(move || {
                // A path with a zero byte is an error in Python.
                !wanted.contains('\0') && {
                    let wanted = resolve(Path::new(&wanted));
                    homes.iter().any(|home| resolve(Path::new(home)) == wanted)
                }
            });
            Ok(is_known.await.unwrap_or_default())
        }
    ),
];

fn check(params: &Value) -> Step<()> {
    let is_right = |(name, value): (&String, &Value)| match name.as_str() {
        "staged_upload" => value.is_null() || value.is_object(),
        name => FIELDS.contains(&name) && value.is_string(),
    };
    let params = params.as_object();
    if params.is_some_and(|params| params.iter().all(is_right)) {
        Ok(())
    } else {
        Err(refusal("invalid_params"))
    }
}

/// A refusal with a text for the client. Python makes the text short.
pub(super) async fn refused_with(
    any: &Live<'_>,
    reason: &str,
    field: &str,
    detail: &str,
) -> Step<HermesError> {
    let named = json!({"field": field, "detail": detail});
    let error = any
        .other(REFUSED)
        .part_of_named("", [reason], named)
        .await?;
    Ok(HermesError::made(REFUSED, &error))
}

async fn attach(connection: &Live<'_>, chat: &Opened<'_>) -> Step<Value> {
    let owner = &chat.owner;
    let policy = policy_of(chat).await?;
    let to_thread = own(owner, "asyncio.to_thread");
    let work = async {
        let folder: Value = if let Some(policy) = &policy {
            policy.field("cwd").await?
        } else {
            let find = own(owner, "_messaging_attachment_cwd");
            let source = chat.live.child("source").await?;
            to_thread.call("", (find, owner, source)).await?
        };
        let session =
            json!({"cwd": folder, "profile_home": owner.field::<Value>("profile_id").await?});
        let session = owner.other("builtins:dict").part_of("", [session]).await?;
        let known = json!({
            "session": session, "authority": owner, "params": connection.given("params"),
            "has_policy": policy.is_some(),
        });
        let done = in_thread(owner, STAGE, known).await?;
        let done = done.ok_or_else(|| refusal("invalid_params"))?;
        Ok((
            session,
            done.part_of("__getitem__", [0]).await?,
            done.value::<Value>(1).await?,
        ))
    };
    let done: Step<_> = work.await;
    let (session, stored, is_new) = match done {
        Ok(done) => done,
        Err(error) => return Err(reason_of(owner, error).await?),
    };
    let (name, path): (Value, String) = (
        stored.field("name").await?,
        owner.function("builtins:str", [&stored]).await?,
    );
    // The folder of a chat app chat can change, so its path is complete.
    let short: Value = if policy.is_some() {
        owner
            .function("tui_gateway.server:_attachment_ref_path", (session, stored))
            .await?
    } else {
        json!(path)
    };
    let text: Value = owner
        .function("tui_gateway.server:_format_ref_value", [&short])
        .await?;
    Ok(json!({
        "attached": true, "name": name, "path": path, "ref_path": short,
        "ref_text": format!("@file:{}", shown(&text)), "uploaded": is_new,
    }))
}

async fn reason_of(owner: &Live<'_>, error: HermesError) -> Step<HermesError> {
    if error.is_cancel() || is_a(owner, &error, &[REFUSED]).await? {
        return Ok(error);
    }
    if is_a(
        owner,
        &error,
        &["builtins:ValueError", "builtins:OverflowError"],
    )
    .await?
    {
        return Ok(refusal("invalid_params").because(&error));
    }
    let closed = "tui_gateway.prompt_attachments:AttachmentReadPermissionError";
    if is_a(owner, &error, &[closed]).await? {
        let text = "gateway cannot read the attached file (permission denied)";
        return Ok(refusal("permission_denied")
            .with("field", "path")
            .with("detail", text)
            .because(&error));
    }
    if is_a(owner, &error, &["builtins:OSError"]).await? {
        return Ok(refusal("storage_unavailable").because(&error));
    }
    Ok(error)
}

/// The folder in which the turn of a chat of a chat app looks for files.
async fn workspace(owner: &Live<'_>, source: Option<Live<'_>>) -> Step<String> {
    let refused = || refusal("permission_denied");
    let source = source.ok_or_else(refused)?;
    let app: Value = source.field("platform.value").await?;
    let is_chat_app = "gateway.session_route_recovery:_messaging_platform";
    if owner.made_by(is_chat_app, [app]).await?.is_none() {
        return Err(refused());
    }
    let home: String = owner.field("profile_id").await?;
    let home = resolve(Path::new(&home));
    let gateway = owner.part("runner").await?;
    let routed = "gateway.run_profile_home:resolve_profile_home_for_source";
    let routed: HermesPath = match owner.function(routed, (&gateway, &source)).await {
        Err(error)
            if is_a(
                owner,
                &error,
                &["gateway.profile_routing:ProfileRouteRejected"],
            )
            .await? =>
        {
            return Err(refusal("profile_mismatch").because(&error));
        }
        routed => routed?,
    };
    if resolve(&routed.path) != home {
        return Err(refusal("profile_mismatch"));
    }
    if !home.is_dir() {
        return Err(refusal("storage_unavailable"));
    }
    let folder = "gateway.session_context_refs:_inbound_cwd";
    let folder: Value = match owner.function(folder, (gateway, source)).await {
        Err(error)
            if is_a(
                owner,
                &error,
                &["terminal_backends.terminal_scope:TerminalPolicyUnavailable"],
            )
            .await? =>
        {
            let text = "the profile terminal policy cannot be read";
            return Err(refused_with(owner, "storage_unavailable", "terminal", text)
                .await?
                .because(&error));
        }
        folder => folder?,
    };
    if !is_true(&folder) {
        return Err(refusal("storage_unavailable"));
    }
    let work = async {
        // The turn finds the folder in the same way.
        let path = owner.other("pathlib:Path").part_of("", [folder]).await?;
        let path = path
            .part_of("expanduser", ())
            .await?
            .part_of("resolve", ())
            .await?;
        owner.function("builtins:str", [path]).await
    };
    match work.await {
        Err(error)
            if is_a(
                owner,
                &error,
                &["builtins:RuntimeError", "builtins:OSError"],
            )
            .await? =>
        {
            let text = "the workspace cannot be resolved";
            Err(refused_with(owner, "storage_unavailable", "terminal", text)
                .await?
                .because(&error))
        }
        path => path,
    }
}
