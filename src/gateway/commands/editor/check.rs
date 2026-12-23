//! Whether the wish of an editor is right, and how its list of servers stays out of the database.

use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::super::{
    loose::text,
    step::{Explain, Step, refusal, wrong},
};
use crate::gateway::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Plain, PlainRef, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.session_local_mcp:_json", &[], |call| {
        let Plain(value) = call.get("value")?;
        Some(to_json(&value).ok()?.into())
    }),
    Rule::plain("gateway.session_local_mcp:fingerprint", &[], |call| {
        let Plain(servers) = call.get("servers")?;
        Some(digest_of(&servers).ok()?.into())
    }),
    function!("gateway.session_local_mcp:validate_servers", |call| {
        let any = Live::name(&call, "acp.schema:McpServerStdio");
        let Plain(servers) = call.get("servers")?;
        check_servers(&any, &servers).await.map(|()| Value::Null)
    }),
    function!("gateway.session_local_mcp:private_editor_request", |call| {
        let request = Live::argument(&call, "request");
        let secrets = Live::optional(&call, "private");
        let Plain(editor) = request.call("get", ["editor"]).await.ok()?;
        let editor = if is_true(&editor) { editor } else { json!({}) };
        let servers = editor
            .as_object()?
            .get("mcp_servers")
            .filter(|value| is_true(value));
        hide(&request, secrets, &editor, servers)
            .await
            .map(|()| Value::Null)
    }),
    function!(
        "gateway.session_local_mcp:private_mutation_payload",
        |call| {
            let payload = Live::argument(&call, "payload");
            let operation: String = call.get("operation")?;
            match (operation.as_str(), call.get("payload")) {
                ("editor_mcp" | "branch", Some(Plain(content))) => {
                    hide_change(&payload, operation == "branch", &content).await
                }
                ("editor_mcp" | "branch", None) => None?,
                _ => Ok(json!(Tuple {
                    items: (payload, Value::Null)
                })),
            }
        }
    ),
    function!("gateway.session_local_editor:validate_editor", |call| {
        let any = Live::name(&call, "acp.schema:McpServerStdio");
        let Plain(editor) = call.get("editor")?;
        check_editor(&any, &call.get("source")?, &editor)
            .await
            .map(|()| Value::Null)
    }),
];

const SERVERS: &str = "editor.mcp_servers";

/// The text of the value with sorted names. The digest and the saved tools need the same text each time.
pub(super) fn to_json(value: &Value) -> Step<String> {
    python::json_dumps_compact(&python::sorted(value.clone()))
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))
}

/// The digest of a list of servers. The database has only this.
pub(super) fn digest_of(servers: &Value) -> Step<String> {
    Ok(hash(&to_json(servers)?))
}

pub(super) fn hash(text: &str) -> String {
    base16ct::lower::encode_string(&Sha256::digest(text))
}

/// Refuses a list that the editor protocol does not allow. The reason never has a value of the list in it.
pub(super) async fn check_servers(any: &Live<'_>, servers: &Value) -> Step<()> {
    let bad = |why: String| Err(wrong(SERVERS).explain(why));
    let Some(list) = servers.as_array() else {
        let class = python::class_name(servers);
        return bad(format!("must be a list, got {class}"));
    };
    if list.len() > 16 {
        return bad(format!("at most 16 servers, got {}", list.len()));
    }
    if to_json(servers)?.len() > 65536 {
        return bad("the serialized server list exceeds 65536 bytes".to_owned());
    }
    let mut names = Vec::new();
    for server in list {
        match name_of(any, server).await {
            Ok(name) if name.is_empty() || names.contains(&name) => {
                let error = HermesError::new("builtins:ValueError", "duplicate server");
                return bad("unusable server spec: duplicate server".to_owned())
                    .map_err(|bad: HermesError| bad.because(&error));
            }
            Ok(name) => names.push(name),
            Err(error) => {
                let why = why_unusable(any, &error).await?;
                return bad(format!("unusable server spec: {why}"))
                    .map_err(|bad: HermesError| bad.because(&error));
            }
        }
    }
    Ok(())
}

/// The name of a server. The classes of the editor protocol check its other fields.
async fn name_of(any: &Live<'_>, server: &Value) -> Step<String> {
    let Some(fields) = server.as_object() else {
        let class = python::class_name(server);
        let error = format!("'{class}' object has no attribute 'get'");
        return Err(HermesError::new("builtins:AttributeError", error));
    };
    let class = match fields.get("type") {
        None => "McpServerStdio",
        Some(Value::String(kind)) => match kind.as_str() {
            "stdio" => "McpServerStdio",
            "http" => "McpServerHttp",
            "sse" => "McpServerSse",
            _ => return Err(HermesError::new("builtins:KeyError", kind.as_str())),
        },
        Some(kind @ (Value::Array(_) | Value::Object(_))) => {
            let class = python::class_name(kind);
            let error = format!("cannot use '{class}' as a dict key (unhashable type: '{class}')");
            return Err(HermesError::new("builtins:TypeError", error));
        }
        Some(kind) => return Err(HermesError::new("builtins:KeyError", kind.clone())),
    };
    let class = any.other(&format!("acp.schema:{class}"));
    let model = class.part_of("model_validate", [PlainRef(server)]).await?;
    model.field("name").await
}

/// The place and the kind of each fault. The text of the error has the values too, and a value can be a password.
async fn why_unusable(any: &Live<'_>, error: &HermesError) -> Step<String> {
    #[derive(Deserialize)]
    struct Fault {
        loc: Tuple<Vec<Value>>,
        r#type: String,
    }

    match error.class_name() {
        "ValidationError" => {}
        class @ ("AttributeError" | "KeyError" | "TypeError" | "ValueError") => {
            return Ok(class.to_owned());
        }
        _ => return Err(error.clone()),
    }
    let named = json!({"include_input": false, "include_context": false, "include_url": false});
    let faults = any
        .other("operator:methodcaller")
        .part_of_named("", ["errors"], named)
        .await?;
    let faults: Vec<Fault> = faults.call("", [error]).await?;
    let faults = faults.iter().map(|fault| {
        let place: Vec<_> = fault.loc.items.iter().map(text).collect();
        format!("{}: {}", place.join("."), fault.r#type)
    });
    Ok(faults.collect::<Vec<_>>().join("; "))
}

/// Refuses a wrong wish of an editor, and names the field.
pub(super) async fn check_editor(any: &Live<'_>, source: &Value, editor: &Value) -> Step<()> {
    if editor.is_null() {
        return Ok(());
    }
    if *source != "acp" {
        let source = text(source);
        let why = format!("an editor policy is only accepted from an ACP launch, not {source}");
        return Err(wrong("editor").explain(why));
    }
    let Some(fields) = editor.as_object() else {
        let class = python::class_name(editor);
        return Err(wrong("editor").explain(format!("must be a mapping, got {class}")));
    };
    let is_known = |name: &str| ["mcp_servers", "edit_approval_policy"].contains(&name);
    if let Some(name) = fields.keys().filter(|name| !is_known(name)).min() {
        return Err(wrong(&format!("editor.{name}")).explain("unknown editor key"));
    }
    if fields
        .get("edit_approval_policy")
        .is_some_and(|policy| *policy != "ask")
    {
        let why = "must be 'ask': every edit is approved one at a time";
        return Err(wrong("editor.edit_approval_policy").explain(why));
    }
    check_servers(any, fields.get("mcp_servers").unwrap_or(&json!([]))).await
}

/// Moves the servers of a new chat out of the request, before the request is saved.
async fn hide(
    request: &Live<'_>,
    secrets: Option<Live<'_>>,
    editor: &Value,
    servers: Option<&Value>,
) -> Step<()> {
    let Some(servers) = servers else {
        return Ok(());
    };
    let Some(secrets) = secrets else {
        return Err(refusal("launch_credentials_unavailable"));
    };
    let key = request.other("gateway.session_local_mcp:PRIVATE_KEY");
    secrets.put("", key, PlainRef(servers)).await?;
    let mut editor = editor.clone();
    editor["mcp_servers"] = json!({"fingerprint": digest_of(servers)?});
    request.put("", "editor", Plain(editor)).await
}

/// The same for a change of the servers and for a branch. It gives what the database gets, and the servers.
async fn hide_change(payload: &Live<'_>, is_branch: bool, content: &Value) -> Step<Value> {
    let fields = content.as_object();
    let servers = fields.and_then(|fields| fields.get("mcp_servers"));
    let Some((fields, servers)) = fields
        .zip(servers)
        .filter(|(fields, _)| is_branch || fields.len() == 1)
    else {
        return if is_branch {
            Ok(json!(Tuple {
                items: (payload, Value::Null)
            }))
        } else {
            Err(refusal("invalid_params"))
        };
    };
    check_servers(payload, servers).await?;
    let mut fields: Map<_, _> = fields.clone();
    fields.insert(
        "mcp_servers".to_owned(),
        json!({"fingerprint": digest_of(servers)?}),
    );
    let items = (Plain(Value::Object(fields)), PlainRef(servers));
    Ok(json!(Tuple { items }))
}
