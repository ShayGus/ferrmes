//! `/save`: sends the chat as a file.

use serde_json::{Value, json};

use super::{
    command::Place,
    step::{Step, except, is_a},
};
use crate::gateway::{
    python::words,
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_save_command",
        save
    ),
    function!(WRITE, |call| {
        let content = Live::argument(&call, "export_data");
        write(&content, call.get("fmt")?, call.get("temp_path")?).await
    }),
];

/// It writes the file, so it runs in another thread.
const WRITE: &str = "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_save_command.<locals>._render_and_write";

async fn save(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let args = place.args().await?;
    let mut args: Vec<_> = words(&args).collect();
    let hides_secrets = args
        .last()
        .is_some_and(|last| ["redact", "--redact"].contains(&last.to_lowercase().as_str()));
    if hides_secrets {
        args.pop();
    }
    let usage = async || {
        let usage = gateway.other("hermes_cli.session_export:SAVE_USAGE");
        usage.field::<String>("").await
    };
    let Some(format) = args.first() else {
        return usage().await;
    };
    let read = "hermes_cli.session_export:normalize_save_format";
    let format: Value = match gateway.function(read, [format]).await {
        Err(error) if is_a(gateway, &error, &["builtins:ValueError"]).await? => {
            return Ok(format!("{}\n\n{}", error.text(), usage().await?));
        }
        format => format?,
    };
    let id = place.chat().await?.id;
    let Some(store) = gateway.child("persistence").await? else {
        let none = "gateway.shared.session_db_unavailable";
        return place.text(none, json!({})).await;
    };
    // Only the last part counts, so that a name with a path is no problem.
    let name = args.get(1).copied().unwrap_or_default();
    let mut name: String = place.function("os.path:basename", [name]).await?;
    if name.is_empty() {
        let default = "hermes_cli.session_export:default_save_filename";
        name = place.function(default, (&id, &format)).await?;
    }
    let load = gateway.other("hermes_cli.session_export:load_save_snapshot");
    let named = json!({"persistence": store});
    let content = gateway
        .other("asyncio:to_thread")
        .make_named("", (load, &store, &id, &format), named)
        .await;
    let too_large = "persistence.core.errors:ExportTooLarge";
    let content = match content {
        Err(error) if is_a(gateway, &error, &[too_large]).await? => {
            return gateway.function("builtins:str", [error]).await;
        }
        content => content?,
    };
    let mut content = match content {
        Some(content) if content.is_true().await? => content,
        _ => {
            let values = json!({"session_id": id});
            return place.text("gateway.save.no_messages", values).await;
        }
    };
    if hides_secrets {
        let hide = "hermes_cli.session_export_md:redact_session_data";
        content = gateway.other(hide).part_of("", [content]).await?;
    }
    let named = json!({"prefix": "hermes_save_"});
    let folder: String = gateway
        .other("tempfile:mkdtemp")
        .call_named("", (), named)
        .await?;
    let file = std::path::Path::new(&folder).join(&name);
    let file = file.to_string_lossy();
    let known = json!({"export_data": content, "fmt": format, "temp_path": file});
    let work = async {
        let write = gateway.callback(WRITE, known, &[]).await?;
        place.off_loop::<Value>([write]).await?;
        let app = match place.app().await? {
            Some(app) if app.is_true().await? => app,
            _ => return place.text("gateway.save.no_adapter", json!({})).await,
        };
        let caption = place.text("gateway.save.caption", json!({"filename": name}));
        let named = json!({
            "chat_id": place.source.field::<Value>("chat_id").await?, "file_path": file,
            "caption": caption.await?, "file_name": name,
        });
        app.call_named::<Value>("send_document", (), named).await?;
        place.text("gateway.save.complete", json!({})).await
    };
    let answer = work.await;
    for (remove, path) in [("os:remove", &*file), ("os:rmdir", &folder)] {
        if except(place.function::<Value>(remove, [path]).await)?.is_err() {
            break;
        }
    }
    match except(answer)? {
        Err(error) => {
            tracing::warn!("Session /save failed: {}", error.text());
            let values = json!({"error": error});
            place.text("gateway.save.failed", values).await
        }
        answer => answer,
    }
}

/// Writes the chat into the file in this format.
async fn write(content: &Live<'_>, format: Value, file: Value) -> Step<Value> {
    let render = "hermes_cli.session_export:render_session_for_save";
    let text = content.made_by(render, (content, format)).await?;
    let file = content.other("pathlib:Path").part_of("", [file]).await?;
    file.call_named("write_text", [text], json!({"encoding": "utf-8"}))
        .await
}
