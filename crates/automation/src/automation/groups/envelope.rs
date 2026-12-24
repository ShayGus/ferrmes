//! What Hermes does around each command for the group chats: it gives the command to the gateway that has the chats,
//! looks for the service and the storage, and makes an answer of an error.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::{
    access::ask::{Done, except, things},
    busy::made,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner},
        values::{Object, is_true},
    },
    turn::tools::given,
};

/// The name in the module of Hermes.
macro_rules! here {
    ($name:literal) => {
        concat!("tui_gateway.methods_groups:", $name)
    };
}

const DECORATE: &str = here!("_room_method.<locals>.dec");
const HANDLER: &str = here!("_room_method.<locals>.dec.<locals>.handler");
const PASS: &str = here!("_passthrough.<locals>.handler");
/// What each handler knows about its command.
const KNOWN: [&str; 11] = [
    "name",
    "code",
    "room_code",
    "replica_only",
    "with_reason",
    "service_code",
    "service_message",
    "store",
    "admits",
    "error_class",
    "owner_call",
];
/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "fn",
    "params",
    "params_in",
    "server",
    "target",
    "_active_store",
];

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(here!("bind_server"), |call| async {
        let server = Live::argument(call, "server");
        let modules = Object::name("sys:modules");
        let module = made("operator:getitem", &(modules, "tui_gateway.methods_groups"));
        let args = (module, "_bound_server", &server);
        server.function::<()>("builtins:setattr", args).await?;
        let policy = Object::name(here!("_profile_execution_policy"));
        server.set("_profile_execution_policy", policy).await
    })
    .keeps(KEPT),
    flow!(here!("_room_method"), |call| async {
        let mut known = Map::from_iter(KNOWN.map(|name| (name.to_owned(), given(name))));
        let names = [
            ("error_class", here!("_room_error_class")),
            ("owner_call", here!("_forward_to_owner")),
        ];
        for (cell, name) in names {
            known.insert(cell.to_owned(), json!(Object::name(name)));
        }
        let near = Live::name(call, here!("method"));
        near.callback(DECORATE, known.into(), &["fn"]).await
    }),
    inner!(DECORATE, |call| async {
        let near = Live::name(call, here!("method"));
        let mut known = Map::from_iter(KNOWN.map(|name| (name.to_owned(), given(name))));
        known.insert("fn".to_owned(), given("fn"));
        let params = ["rid", "params", "_active_store"];
        let handler = near.callback(HANDLER, known.into(), &params).await?;
        if let Some(handler) = &handler {
            handler.set("__doc__", given("fn.__doc__")).await?;
        }
        let register = near.part_of("", [given("name")]).await?;
        register.make("", [handler]).await
    })
    .keeps(KEPT),
    inner!(HANDLER, |call,
                     name: String,
                     service_code: Option<i64>,
                     service_message: String,
                     store: bool| async {
        let work = Live::argument(call, "fn");
        let (rid, params) = (given("rid"), given("params"));
        let forward = work.given("owner_call");
        if let Some(answer) = forward.make("", (&rid, name, &params)).await? {
            return Ok(json!(answer));
        }
        let mut args = vec![rid.clone(), params];
        if let Some(code) = service_code {
            let find = "tui_gateway.server:get_hosted_room_service";
            let Some(service) = work.made_by(find, ()).await? else {
                let is_new: bool = known(call, "admits")?;
                let more = is_new.then(|| json!({"admitted": false}));
                return Ok(refusal(&rid, code, service_message, more));
            };
            args.push(json!(service));
        }
        if store {
            let open = Live::optional(call, "_active_store");
            let open = open.unwrap_or_else(|| work.other(here!("_active_store")));
            args.push(json!(open.make("", ()).await?));
        }
        match except(work.make("", args).await)? {
            Ok(answer) => Ok(json!(answer)),
            Err(error) => refused(call, &rid, &error).await,
        }
    })
    .keeps(KEPT),
    flow!(here!("_passthrough"), |call, replica_only: bool| async {
        let near = Live::name(call, here!("_room_method"));
        let named = json!({
            "code": given("code"), "room_code": given("room_code"), "replica_only": replica_only,
            "with_reason": !replica_only, "store": true,
        });
        let register = near.part_of_named("", [given("name")], named).await?;
        let known = json!({
            "module": given("module"), "fn_name": given("fn_name"), "params": given("params"),
            "wrap": given("wrap"),
        });
        let handler = near
            .callback(PASS, known, &["rid", "params_in", "target"])
            .await?;
        if let Some(handler) = &handler {
            handler.set("__doc__", given("doc")).await?;
        }
        register.make("", [handler]).await.map(drop)
    }),
    inner!(PASS, |call,
                  module: String,
                  fn_name: String,
                  wrap: Option<String>| async {
        let request = Live::argument(call, "params_in");
        let mut named = Map::from_iter([("placement".to_owned(), "shared".into())]);
        for row in things(&request, given("params")).await? {
            let (name, value) = if row.is_one_of(&["builtins:str"]).await? {
                let name: String = row.field("").await?;
                let value = made("operator:methodcaller", &("get", &name));
                (name, made("operator:call", &(value, &request)))
            } else {
                let read = made("operator:getitem", &(&row, 1));
                (
                    row.value(0).await?,
                    made("operator:call", &(read, &request)),
                )
            };
            named.insert(name, value);
        }
        let work = request.other(&format!("{module}:{fn_name}"));
        let result = work.make_named("", [given("target")], named.into()).await?;
        let result = match wrap.filter(|name| !name.is_empty()) {
            Some(name) => json!({name: result}),
            None => json!(result),
        };
        Ok(json!({"jsonrpc": "2.0", "id": given("rid"), "result": result}))
    })
    .keeps(KEPT),
];

fn refusal(rid: &Value, code: i64, text: String, more: Option<Value>) -> Value {
    made("tui_gateway.server:_err", &(rid, code, text, more))
}

/// What the handler knows about its command.
fn known<T: DeserializeOwned>(call: &Call, name: &str) -> Done<T> {
    call.get(name).ok_or_else(for_python)
}

/// The answer to a command that did not work.
async fn refused(call: &Call, rid: &Value, error: &HermesError) -> Done<Value> {
    let near = Live::argument(call, "fn");
    let part = |name: &str| made("builtins:getattr", &(error, name, Value::Null));
    let was_taken: Value = near.function("copy:copy", [part("admitted")]).await?;
    let mut more = Map::new();
    if was_taken == false {
        more.insert("admitted".to_owned(), false.into());
    }
    let class = (given("error_class"), given("replica_only"));
    let is_known = (error, made("operator:call", &class));
    let code = match known(call, "room_code")? {
        Some(code) if near.function("builtins:isinstance", is_known).await? => {
            if known(call, "with_reason")? {
                let reason: Value = near.function("copy:copy", [part("reason")]).await?;
                if is_true(&reason) {
                    more.insert("reason".to_owned(), reason);
                }
            }
            code
        }
        _ => known(call, "code")?,
    };
    let more = Some(more).filter(|more| !more.is_empty());
    Ok(refusal(rid, code, error.text(), more.map(Value::Object)))
}
