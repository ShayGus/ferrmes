//! The connections to the servers of an editor while an answer works with them. The first answer opens them, and the
//! last one closes them, unless a person looks at the chat.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    super::{
        loose::Pairs,
        step::{Step, each, is_a, log_error, new, refusal},
    },
    check::{digest_of, to_json},
    held::{by_index, connected, disconnect, held, is_viewed},
    tools::{BORROW, borrowed, kept, list_of},
};
use crate::{
    python,
    rules::{
        Call, Rule,
        live::Live,
        macros::inner,
        values::{Plain, PlainRef, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    inner!("gateway.session_local_mcp:_Held.__init__", |call| async {
        let first =
            json!({"lock": new("threading:Lock", (), json!({})), "users": 0, "fingerprint": null});
        Live::argument(call, "self")
            .call::<Value>("__dict__.update", [first])
            .await
    }),
    inner!(BORROW, |call,
                    scope: String,
                    servers: Plain,
                    names: Pairs<usize, String>,
                    cwd: Value| {
        let borrow = Borrow {
            authority: Live::argument(call, "authority"),
            scope,
            servers: servers.0,
            names: names.into_vec(),
            folder: cwd,
            is_partial: is_true(&call.get("partial")?),
        };
        async move { borrow.give(call).await }
    }),
    inner!("gateway.session_local_mcp:editor_mcp_scope", |call| async {
        let authority = Live::argument(call, "authority");
        give_tools(call, &authority, &Live::argument(call, "policy")).await
    }),
    inner!(
        "gateway.session_local_mcp:_live_tools_changed",
        |call, scope: String, names: Pairs<usize, String>| async {
            let any = Live::name(call, LOOP);
            let names = names.into_vec().into_iter().map(|(_, name)| name);
            has_new_tools(&any, &scope, names.collect()).await
        }
    ),
    function!(ASK_ALL, |call| {
        ask_all(&Live::argument(&call, "held")).await
    })
    .in_step(),
    function!(ASK_ONE, |call| {
        let server = Live::argument(&call, "server");
        let ask = async {
            let Some(session) = server.child("session").await? else {
                return Ok(Value::Null);
            };
            let args = (
                session.part("list_tools").await?,
                "tools",
                server.field::<Value>("name").await?,
            );
            let all = server.other("tools.mcp.connection:_paginate_full_list");
            all.make("", args).await.map(|tools| json!(tools))
        };
        server.hold("_rpc_lock", ask).await
    })
    .in_step(),
];

const LOOP: &str = "tools.mcp.runtime:_run_on_mcp_loop";
const ASK_ALL: &str = "gateway.session_local_mcp:_live_tools_changed.<locals>.relist_all";
const ASK_ONE: &str = "gateway.session_local_mcp:_live_tools_changed.<locals>.relist";
/// How long all servers have for their answer, in seconds.
const TIME: &str = "gateway.session_local_mcp:_RELIST_TIMEOUT";

/// What an answer needs from the servers of the editor.
struct Borrow<'a> {
    authority: Live<'a>,
    scope: String,
    servers: Value,
    names: Vec<(usize, String)>,
    /// The programs of the servers run in this folder.
    folder: Value,
    /// Whether a server can be missing. Only the first choice of the tools allows it.
    is_partial: bool,
}

impl Borrow<'_> {
    async fn give(&self, call: &Call) -> Step<()> {
        let held = held(&self.authority, &self.scope).await?;
        let work = async {
            let open = held.hold("lock", self.open(&held)).await?;
            let done = self.give_open(call, open).await;
            held.hold("lock", self.give_back(&held)).await?;
            done
        };
        let scope = self.authority.other("tools.registry:session_tool_scope");
        scope.within("", [&self.scope], work).await
    }

    /// The places of the servers that have a connection now.
    async fn connected(&self) -> Step<Vec<i64>> {
        let find = "tools.mcp.runtime:live_mcp_server_names_in_scope";
        let names = self.names.iter();
        let names =
            names.filter_map(|(index, name)| Some((i64::try_from(*index).ok()?, name.clone())));
        connected(
            &self.authority.other(find),
            names.collect(),
            &self.scope.as_str().into(),
        )
        .await
    }

    async fn open(&self, held: &Live<'_>) -> Step<Vec<i64>> {
        let wanted = digest_of(&json!([self.servers, self.folder]))?;
        let known: Option<String> = held.field("fingerprint").await?;
        if known.is_some_and(|known| known != wanted) {
            // The chat got other keys or another folder. No answer may go on with the old ones.
            if is_true(&held.field("users").await?) {
                return Err(refusal("session_busy"));
            }
            disconnect(held, &self.scope).await?;
        }
        let mut open = self.connected().await?;
        if open.len() != self.names.len() {
            let any = &self.authority;
            let settings = any.other("gateway.session_local_mcp:_configs");
            let args = (PlainRef(&self.servers), by_index(&self.names), &self.folder);
            let start = async {
                let settings = settings.part_of("", args).await?;
                any.function::<IgnoredAny>("tools.mcp.manager:register_mcp_servers", [settings])
                    .await
            };
            let own = any.other("tools.mcp.models:session_owned_registration");
            own.within("", (), start).await?;
            open = self.connected().await?;
        }
        held.set("fingerprint", wanted).await?;
        let users: i64 = held.field("users").await?;
        held.set("users", users + 1).await?;
        Ok(open)
    }

    async fn give_open(&self, call: &Call, open: Vec<i64>) -> Step<()> {
        if open.len() != self.names.len() && !self.is_partial {
            return Err(refusal("acp_mcp_discovery_failed"));
        }
        let is_open =
            |index: &usize| i64::try_from(*index).is_ok_and(|index| open.contains(&index));
        let sets = self.names.iter().filter(|(index, _)| is_open(index));
        let sets: Vec<_> = sets.map(|(_, name)| format!("mcp-{name}")).collect();
        let all = self.authority.other("tools.registry:registry");
        let names: Vec<String> = all.call("get_all_tool_names", ()).await?;
        let set_of = all.part("get_toolset_for_tool").await?;
        let set_of: Vec<Value> = each(&set_of, &names).await?.field("").await?;
        let is_own = |set: &Value| {
            set.as_str()
                .is_some_and(|set| sets.iter().any(|own| own == set))
        };
        let own = names.into_iter().zip(set_of).filter(|(_, set)| is_own(set));
        let mut own: Vec<_> = own.map(|(name, _)| name).collect();
        own.sort_unstable();
        let tools = each(&all.part("get_schema").await?, &own).await?;
        let tools = new(
            "builtins:dict",
            [new("builtins:zip", (own, tools), json!({}))],
            json!({}),
        );
        call.give::<IgnoredAny>(Tuple {
            items: (tools, open),
        })
        .await
        .map(drop)
    }

    async fn give_back(&self, held: &Live<'_>) -> Step<()> {
        let users = held.field::<i64>("users").await? - 1;
        held.set("users", users).await?;
        if users == 0 && !is_viewed(&self.authority, &self.scope).await? {
            disconnect(held, &self.scope).await?;
        }
        Ok(())
    }
}

/// The scope of an answer that uses the tools of the editor. They must be the ones that the chat was started with.
async fn give_tools(call: &Call, authority: &Live<'_>, policy: &Live<'_>) -> Step<()> {
    let Some((value, kept)) = kept(policy).await? else {
        return call.give::<IgnoredAny>(Value::Null).await.map(drop);
    };
    let Some(servers) = list_of(authority, &kept).await? else {
        return Err(refusal("launch_credentials_unavailable"));
    };
    let names = "gateway.session_local_mcp:_frozen_names";
    let names: Value = authority
        .function(names, (PlainRef(&value), PlainRef(&servers)))
        .await?;
    let folder: Value = policy.field("cwd").await?;
    let args = (authority, &kept.scope, PlainRef(&servers), names, folder);
    let scope = authority.other(BORROW).open("", args, json!({})).await?;
    let work = async {
        let (tools, _) = borrowed(&scope.object()?).await?;
        if !python::equal(&tools, &value["schemas"]) {
            // The chat gets new tools only between two answers.
            return Err(refusal("acp_mcp_schema_changed"));
        }
        call.give::<IgnoredAny>(Value::Null).await.map(drop)
    };
    let done = work.await;
    scope.leave(done).await
}

/// Whether a server has other tools now than at the start of its connection. A server that does not answer in time
/// counts as one without a change.
async fn has_new_tools(run: &Live<'_>, scope: &str, names: Vec<String>) -> Step<bool> {
    let find = run.other("tools.mcp.runtime:live_mcp_servers_in_scope");
    let held = find.part_of("", (names, scope)).await?;
    let ask = run.callback(ASK_ALL, json!({"held": held}), &[]).await?;
    let time: f64 = run.other(TIME).field("").await?;
    let answers = run
        .part_of_named("", [ask], json!({"timeout": time + 1.0}))
        .await;
    let answers = match answers {
        Ok(answers) => answers,
        Err(error) => {
            let quiet = [
                "builtins:RuntimeError",
                "builtins:TimeoutError",
                "builtins:InterruptedError",
            ];
            if !is_a(run, &error, &quiet).await? {
                return Err(error);
            }
            let text = format!("Editor MCP drift check of {scope} failed");
            log_error(run, "gateway.session_local_mcp", "warning", &text, &error).await?;
            return Ok(false);
        }
    };
    for index in 0..answers.length().await? {
        let answer = answers.part_of("__getitem__", [index]).await?;
        let (Some(server), Some(tools)) = (answer.item(0).await?, answer.item(1).await?) else {
            continue;
        };
        if shown(&tools).await? != shown(&server.part("_tools").await?).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn shown(tools: &Live<'_>) -> Step<String> {
    let show = new(
        "operator:methodcaller",
        ["model_dump"],
        json!({"mode": "json"}),
    );
    let all = tools.made_by("builtins:map", (show, tools)).await?;
    let all: Vec<Plain> = tools.function("builtins:list", [all]).await?;
    to_json(
        &all.into_iter()
            .map(|Plain(tool)| tool)
            .collect::<Vec<_>>()
            .into(),
    )
}

/// Asks all servers at the same time, on the event loop of the connections. The answer has each server that answered
/// and its tools.
async fn ask_all(held: &Live<'_>) -> Step<Value> {
    let ask = held.callback(ASK_ONE, json!({}), &["server"]).await?;
    let start = held.other("asyncio:ensure_future");
    let mut tasks = Vec::new();
    for index in 0..held.length().await? {
        let server = held.part_of("__getitem__", [index]).await?;
        let work = match &ask {
            Some(ask) => ask.later("", [&server]).await?,
            None => None,
        };
        if let Some(task) = start.later("", [work]).await? {
            tasks.push((server, task));
        }
    }
    let waited = if tasks.is_empty() {
        Ok(())
    } else {
        let time: f64 = held.other(TIME).field("").await?;
        let all: Vec<_> = tasks.iter().map(|(_, task)| task).collect();
        let wait = held.other("asyncio:wait");
        let done = wait.make_named("", [all], json!({"timeout": time})).await;
        done.map(drop)
    };
    for (_, task) in &tasks {
        task.call::<IgnoredAny>("cancel", ()).await?;
    }
    waited?;
    let mut answers = Vec::new();
    for (server, task) in tasks {
        let is_settled = task.says("done", ()).await? && !task.says("cancelled", ()).await?;
        let error = if is_settled {
            task.make("exception", ()).await?
        } else {
            None
        };
        if is_settled && error.is_none() {
            let tools = task.make("result", ()).await?;
            answers.push(Tuple {
                items: (server, tools),
            });
            continue;
        }
        let log = server.other("gateway.session_local_mcp:logger");
        let text = "Editor MCP server %r: tools/list for the drift check failed";
        let name: Value = server.field("name").await?;
        log.call_named::<()>("warning", (text, name), json!({"exc_info": error}))
            .await?;
    }
    Ok(json!(answers))
}
