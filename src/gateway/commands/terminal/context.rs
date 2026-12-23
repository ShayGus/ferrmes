//! `/status` and `/context` of a terminal, and how full the memory of the model is, as a picture of the desktop app.

use serde_json::{Map, Value, json};

use super::{
    super::{
        loose::{clean, grouped, plain, text, whole},
        step::{Step, each, except, new, read, refusal},
    },
    Params, authorize, chat_id, check_names, in_profile, in_thread,
    keep::store,
    window::{idle, resident_replay, settings_of},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_tui_reads:tui_read", |call| {
        let policy = Live::optional(&call, "policy");
        let name: String = call.get("name")?;
        let find = async {
            let source: Value = match &policy {
                Some(policy) => policy.field("source").await?,
                None => Value::Null,
            };
            let render = match name.as_str() {
                _ if source != "tui" => return Ok(Value::Null),
                "status" => STATUS,
                "context" => CONTEXT,
                _ => return Ok(Value::Null),
            };
            Ok(json!(Live::name(&call, render)))
        };
        find.await
    }),
    function!("gateway.session_tui_reads:_stored_id", |call| {
        let authority = Live::argument(&call, "authority");
        stored_id(&authority, &Live::argument(&call, "ref")).await
    }),
    function!(NEWEST, |call| {
        let authority = Live::argument(&call, "authority");
        newest(&authority, &Live::argument(&call, "ref")).await
    }),
    function!("gateway.session_tui_reads:_model_history", |call| {
        let store = Live::argument(&call, "store");
        let rows = for_model(&store, &call.get("tip")?).await;
        rows.map(|rows| json!(rows))
    }),
    function!(STATUS, |call| Show::of(&call).status().await),
    function!(CONTEXT, |call| {
        let word: Value = call.get("arg")?;
        Show::of(&call).context(&clean(&word).to_lowercase()).await
    }),
    function!("gateway.session_tui_reads:run_tui_read", |call| {
        let authority = Live::argument(&call, "authority");
        let chat = Live::argument(&call, "ref");
        let mut known = json!({
            "authority": authority, "ref": chat, "live": Live::argument(&call, "live"),
            "policy": call.get::<Value>("policy")?, "render": Live::argument(&call, "render"),
            "arg": call.get::<Value>("arg")?,
        });
        let run = async {
            known["agent"] = json!(authority.make("agent", [chat]).await?);
            let build = authority.callback(BUILD, known, &[]).await?;
            let text: Value = in_thread(&authority, [build]).await?;
            Ok(json!({"type": "exec", "output": text}))
        };
        run.await
    })
    .in_step(),
    function!(BUILD, |call| {
        let show = Show::of(&call);
        let render = Live::argument(&call, "render");
        let word: Value = call.get("arg")?;
        let build = async {
            let args = (
                &show.authority,
                &show.chat,
                &show.live,
                &show.policy,
                &show.agent,
                word,
            );
            render.call::<Value>("", args).await
        };
        in_folder(&show.authority, &show.live, build).await
    }),
    function!(BREAKDOWN, |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        breakdown(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
    function!(MEASURE, |call| {
        let measure = Measure {
            authority: Live::argument(&call, "authority"),
            chat: Live::argument(&call, "ref"),
            live: Live::argument(&call, "live"),
            agent: Live::optional(&call, "agent"),
            usage: call.get("usage").unwrap_or_default(),
        };
        in_folder(&measure.authority, &measure.live, measure.now()).await
    }),
    function!("gateway.session_tui_reads:_stored_breakdown", |call| {
        let store = Live::argument(&call, "store");
        let row = Live::optional(&call, "row");
        let lines = Live::argument(&call, "conversation");
        let (usage, tip): (Params, Value) = (call.get("usage")?, call.get("tip")?);
        let replay: Value = call.get("replay")?;
        of_row(&store, row.as_ref(), &lines, &usage, &tip, &replay).await
    }),
    Rule::plain("gateway.session_tui_reads:_idle_gauge", &[], |call| {
        let size = call.get("window")?;
        Some(gauge(&call.get("payload")?, size).into())
    }),
    function!("gateway.session_tui_reads:_saved_route", |call| {
        let route = saved_route(Live::optional(&call, "row").as_ref()).await;
        route.map(|route| json!(route))
    }),
    function!("gateway.session_tui_reads:_agent_context_marks", |call| {
        let any = Live::name(&call, "builtins:tuple");
        marks(&any, Live::optional(&call, "agent").as_ref()).await
    }),
];

const STATUS: &str = "gateway.session_tui_reads:_status";
const CONTEXT: &str = "gateway.session_tui_reads:_context";
const NEWEST: &str = "gateway.session_tui_reads:_context_id";
const BUILD: &str = "gateway.session_tui_reads:run_tui_read.<locals>.build";
const BREAKDOWN: &str = "gateway.session_tui_reads:context_breakdown";
const MEASURE: &str = "gateway.session_tui_reads:context_breakdown.<locals>.build";

/// Does the work with the settings of the profile, and in the folder of the chat.
async fn in_folder<T>(
    authority: &Live<'_>,
    live: &Live<'_>,
    work: impl Future<Output = Step<T>>,
) -> Step<T> {
    let folder = authority.other("gateway.session_commands:_session_workspace");
    let args = (authority.part("runner").await?, live.child("source").await?);
    let owner = authority.other("gateway.session_authorities:owner_scope");
    owner
        .within("", [authority], folder.within("", args, work))
        .await
}

/// The id under which the storage has the start of the chat.
async fn stored_id(authority: &Live<'_>, chat: &Live<'_>) -> Step<Value> {
    let id: Value = chat.field("session_id").await?;
    let find = async {
        let store = store(authority).await?;
        let receipt = store.part_of("bindings.receipt", [&id]).await?;
        let entry: Value = receipt.field("entry").await?;
        Ok(entry.get("session_id").filter(|id| is_true(id)).cloned())
    };
    Ok(except(find.await)?.ok().flatten().unwrap_or(id))
}

/// The id of the newest part of the chat. After a summary it is another one.
async fn newest(authority: &Live<'_>, chat: &Live<'_>) -> Step<Value> {
    let id = stored_id(authority, chat).await?;
    store(authority).await?.call("lineage.tip", [id]).await
}

async fn rows<'a>(store: &Live<'a>, id: &Value, wanted: Value) -> Step<Live<'a>> {
    let wanted = new(
        "persistence.conversation.messages:ConversationRequest",
        (),
        wanted,
    );
    let read = "messages.read_conversation";
    store.part_of(read, (id, wanted)).await
}

async fn as_messages<'a>(rows: &Live<'a>, wanted: impl serde::Serialize) -> Step<Live<'a>> {
    let form = rows.other("operator:methodcaller");
    let form = form.part_of("", ["as_openai_message"]).await?;
    each(&form, wanted).await
}

/// The messages that the model gets, as a list in Python. A row with facts about the chat is no message.
async fn for_model<'a>(store: &Live<'a>, id: &Value) -> Step<Live<'a>> {
    let wanted = json!({"repair_alternation": true, "include_row_ids": true});
    let rows = rows(store, id, wanted).await?;
    let role = rows.made_by("operator:attrgetter", ["role"]).await?;
    let roles = new("builtins:map", (role, &rows), json!({}));
    let roles: Vec<String> = rows.function("builtins:list", [roles]).await?;
    let is_message: Vec<_> = roles.iter().map(|role| role != "session_meta").collect();
    let kept = new("itertools:compress", (&rows, is_message), json!({}));
    as_messages(&rows, kept).await
}

// ---- /status and /context ----

/// What a terminal asks about one open chat.
struct Show<'a> {
    authority: Live<'a>,
    chat: Live<'a>,
    live: Live<'a>,
    policy: Live<'a>,
    agent: Option<Live<'a>>,
}

impl<'a> Show<'a> {
    fn of(call: &'a crate::gateway::rules::Call) -> Self {
        Self {
            authority: Live::argument(call, "authority"),
            chat: Live::argument(call, "ref"),
            live: Live::argument(call, "live"),
            policy: Live::argument(call, "policy"),
            agent: Live::optional(call, "agent"),
        }
    }

    /// A field of the agent that is not empty.
    async fn of_agent(&self, name: &str) -> Step<Option<Value>> {
        let value: Option<Value> = match &self.agent {
            Some(agent) => agent.known_field(name).await?,
            None => None,
        };
        Ok(value.filter(is_true))
    }

    async fn status(&self) -> Step<String> {
        let authority = &self.authority;
        let id = stored_id(authority, &self.chat).await?;
        let find = async {
            let row = store(authority).await?.make("sessions.get", [&id]).await?;
            let Some(row) = row else {
                return Ok(json!({}));
            };
            let names = ["started_at", "last_activity_at", "title"];
            let fields: Tuple<[Value; 3]> = read(&row, &names).await?;
            let fields = names.map(str::to_owned).into_iter().zip(fields.items);
            Ok(fields.collect::<Map<_, _>>().into())
        };
        let row = except(find.await)?.unwrap_or_else(|_| json!({}));
        let state = authority.part_of("_handle", [&self.chat]).await?;
        let state: Value = state.field("execution_state").await?;
        let mut named = json!({
            "agent_running": *plain(&state) != "idle", "home": authority.field::<Value>("profile_id").await?,
            "model": null, "provider": null, "tokens": null,
        });
        if let Some(agent) = &self.agent {
            let tokens: Option<Value> = agent.known_field("session_total_tokens").await?;
            named["tokens"] = tokens.unwrap_or_else(|| 0.into());
        } else {
            named["model"] = self.policy.call("current_model", [authority]).await?;
            named["provider"] = self.policy.field("provider").await?;
        }
        let build = authority.other("hermes_cli.status_report:build_status_fields");
        let fields = build
            .part_of_named("", (id, &self.agent, row), named)
            .await?;
        let mut provider: Value = fields.call("__getitem__", ["provider"]).await?;
        if provider == "custom" {
            // The name in the settings says more than the word "custom".
            let model: Value = fields.call("__getitem__", ["model"]).await?;
            let url = match self.of_agent("base_url").await? {
                Some(url) => url,
                None => self.policy.field("base_url").await?,
            };
            let wanted: Option<Value> = match &self.agent {
                Some(agent) => agent.known_field("requested_provider").await?,
                None => None,
            };
            let name = "hermes_cli.runtime_provider_custom:session_provider_identity";
            let name = authority.function::<Value>(name, ("custom", wanted, url, model));
            provider = in_profile(authority, name).await?;
            let set = fields.call::<Value>("__setitem__", ("provider", &provider));
            set.await?;
        }
        let project = "tui_gateway.server:_project_info_for_cwd";
        let folder: Value = self.policy.field("cwd").await?;
        let project: Value = authority.function(project, [folder]).await?;
        let parts = "hermes_cli.status_report:status_sections";
        let parts = authority.function::<Vec<String>>(parts, [provider]);
        let parts = in_profile(authority, parts).await?;
        let lines = "hermes_cli.status_report:status_lines";
        let mut text = vec!["Hermes TUI Status".to_owned(), String::new()];
        text.extend(
            authority
                .function::<Vec<String>>(lines, (&fields, "session_id", "path"))
                .await?,
        );
        if is_true(&project) {
            let name = super::super::loose::to_text(&project["name"]);
            text.push(format!("Project: {name}"));
        }
        let wanted = (
            &fields,
            "title",
            "model",
            "created",
            "last_activity",
            "tokens",
            "agent_running",
        );
        text.extend(authority.function::<Vec<String>>(lines, wanted).await?);
        text.extend(parts);
        Ok(text.join("\n"))
    }

    /// How many messages of each kind the chat has, and what fills the memory of the model.
    async fn context(&self, word: &str) -> Step<String> {
        let authority = &self.authority;
        let id = newest(authority, &self.chat).await?;
        let read = async {
            let wanted = json!({"include_lineage": true, "include_row_ids": true});
            let rows = rows(&store(authority).await?, &id, wanted).await?;
            as_messages(&rows, &rows).await
        };
        let messages: Vec<Params> = match except(read.await)? {
            Ok(rows) if rows.is_true().await? => {
                let profile: Value = authority.field("profile_id").await?;
                let show = "gateway.session_controls:display_projection";
                authority.function(show, (rows, profile)).await?
            }
            _ => Vec::new(),
        };
        let table = match &self.agent {
            Some(agent) => except(self.table(agent, &id, word).await)?.unwrap_or_default(),
            None => Vec::new(),
        };
        let mut lines = vec![if messages.is_empty() {
            "Conversation is empty (no messages yet).".to_owned()
        } else {
            format!("Conversation: {} messages", messages.len())
        }];
        let count = |role: &str| {
            let of_role = messages
                .iter()
                .filter(|message| message.get("role").is_some_and(|own| own == role));
            format!("{role}: {}", of_role.count())
        };
        let counts = ["user", "assistant", "tool", "system"].map(count);
        lines.push(format!("  {}", counts.join(", ")));
        let model = match self.of_agent("model").await? {
            Some(model) => model,
            None => self.policy.call("current_model", [authority]).await?,
        };
        if is_true(&model) {
            lines.push(format!("Model: {}", text(&model)));
        }
        // Hermes always writes this word here.
        lines.push("Provider: auto".to_owned());
        if table.is_empty() {
            lines.extend(self.fill().await?);
        } else {
            lines.push(String::new());
            lines.extend(table);
        }
        Ok(lines.join("\n"))
    }

    /// What fills the memory of the model, as a table.
    async fn table(&self, agent: &Live<'_>, id: &Value, word: &str) -> Step<Vec<String>> {
        let authority = &self.authority;
        let replay = resident_replay(authority, &self.live, Some(agent)).await?;
        let lines = for_model(&store(authority).await?, id).await?;
        let measure = authority.other("agent.context_breakdown:live_context_breakdown");
        let named = json!({"replay": replay});
        let found = measure.part_of_named("", (agent, lines), named).await?;
        let mut details = Value::Null;
        if ["all", "full", "details"].contains(&word) {
            let find = "agent.context_breakdown:compute_context_details";
            let found = authority.function(find, [agent]).await;
            details = except(found)?.unwrap_or_default();
        }
        let show = authority.other("agent.context_breakdown:render_context_breakdown_lines");
        let named = json!({"details": details, "grid": false});
        show.call_named("", [found], named).await
    }

    /// The same in one or two lines, when there is no table.
    async fn fill(&self) -> Step<Vec<String>> {
        let compressor = match &self.agent {
            Some(agent) => agent.child("context_compressor").await?,
            None => None,
        };
        let used = "agent.context_breakdown:display_prompt_tokens";
        let used = whole(&self.authority.function(used, [&compressor]).await?);
        let number = async |name: &str| -> Step<i64> {
            let value: Option<Value> = match &compressor {
                Some(compressor) => compressor.known_field(name).await?,
                None => None,
            };
            Ok(value.as_ref().map_or(0, whole))
        };
        let most = number("context_length").await?;
        let mut lines = Vec::new();
        if used != 0 && most != 0 {
            let part = percent(used, most);
            lines.push(format!(
                "Context usage: {} / {} tokens ({part:.1}%)",
                grouped(used),
                grouped(most)
            ));
        } else if used != 0 {
            lines.push(format!("Context usage: {} tokens", grouped(used)));
        }
        let count = number("compression_count").await?;
        if count != 0 {
            lines.push(format!("Compressions: {}", grouped(count)));
        }
        Ok(lines)
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "Python divides the numbers in the same way"
)]
fn percent(used: i64, most: i64) -> f64 {
    used as f64 / most as f64 * 100.0
}

// ---- The picture of the desktop app ----

async fn breakdown(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    check_names(params, &["session_id", "profile"])?;
    let id = chat_id(chat).await?;
    authorize(client, chat, params, "session:read").await?;
    let authority = client.part("authority").await?;
    let Some(live) = authority.make("sessions.get", [&id]).await? else {
        return Err(refusal("not_found"));
    };
    let agent = authority.make("agent", [chat]).await?;
    let mut usage = Value::Null;
    if agent.is_none() {
        let stats = "gateway.session_usage:stats";
        let args = (client, chat, json!({"session_id": id}));
        usage = client.function(stats, args).await?;
        if usage["usage"].is_object() {
            usage = usage["usage"].take();
        }
    }
    let known =
        json!({"authority": authority, "ref": chat, "live": live, "agent": agent, "usage": usage});
    let measure = client.callback(MEASURE, known, &[]).await?;
    in_thread(client, [measure]).await
}

/// Measures what fills the memory of the model of one open chat.
struct Measure<'a> {
    authority: Live<'a>,
    chat: Live<'a>,
    live: Live<'a>,
    agent: Option<Live<'a>>,
    /// What the storage knows about the tokens of the chat, when it has no agent now.
    usage: Value,
}

impl Measure<'_> {
    async fn now(&self) -> Step<Value> {
        let (authority, live) = (&self.authority, &self.live);
        let store = store(authority).await?;
        let id: Value = authority.function(NEWEST, (authority, &self.chat)).await?;
        // Without an agent the numbers come from the row of the chat, and another program can change it.
        let row = match &self.agent {
            Some(_) => None,
            None => store.make("sessions.get", [&id]).await?,
        };
        let (size, replay) = match &self.agent {
            Some(agent) => (0, resident_replay(authority, live, Some(agent)).await?),
            None => idle(authority, live, row.as_ref()).await?,
        };
        let state = store.part_of("messages.conversation_revision", [&id]);
        let state = state.await?;
        let fields = match &row {
            Some(row) => {
                let names = [
                    "system_prompt",
                    "tool_pin",
                    "prompt_cache_clock",
                    "model",
                    "model_config",
                ];
                let get = row.other("operator:attrgetter").part_of("", names).await?;
                Some(get.part_of("", [row]).await?)
            }
            None => None,
        };
        let items = (
            new("builtins:id", [&self.agent], json!({})),
            &replay,
            marks(authority, self.agent.as_ref()).await?,
            state,
            fields,
        );
        let key = authority.other("builtins:tuple");
        let key = key.part_of("", [Tuple { items }]).await?;
        // To measure takes long, and the desktop app asks often. Nothing changed as long as the key is the same.
        if let Some(last) = live.child("context_breakdown").await?
            && let Some(last_key) = last.item(0).await?
            && authority.function("operator:eq", (last_key, &key)).await?
        {
            return Ok(self.with_size(last.value(1).await?, size));
        }
        let lines = for_model(&store, &id).await?;
        let found = if let Some(agent) = &self.agent {
            let measure = authority.other("agent.context_breakdown:live_context_breakdown");
            let named = json!({"replay": replay});
            let mut found: Params = measure.call_named("", (agent, lines), named).await?;
            let files = "agent.context_file_sources:context_file_sources_for_agent";
            let files: Value = authority.function(files, [agent]).await?;
            found.insert("context_files".to_owned(), files);
            found
        } else {
            let usage = self.usage.as_object().cloned().unwrap_or_default();
            let found = of_row(&store, row.as_ref(), &lines, &usage, &id, &replay);
            found.await?
        };
        let items = (key, &found);
        live.set("context_breakdown", Tuple { items }).await?;
        Ok(self.with_size(found, size))
    }

    /// The size of the memory can change without a change of the chat.
    fn with_size(&self, mut found: Params, size: i64) -> Value {
        if self.agent.is_none() {
            found.extend(gauge(&found, size));
        }
        found.into()
    }
}

/// What fills the memory of a chat without an agent: its instructions and tools as they were at the last turn, and the
/// numbers that the provider sent then.
async fn of_row(
    store: &Live<'_>,
    row: Option<&Live<'_>>,
    lines: &Live<'_>,
    usage: &Params,
    id: &Value,
    replay: &Value,
) -> Step<Params> {
    let (mut prompt, mut clock) = (Value::Null, Value::Null);
    if let Some(row) = row {
        let names = ["system_prompt", "prompt_cache_clock"];
        let fields: Tuple<(Value, Value)> = read(row, &names).await?;
        (prompt, clock) = fields.items;
    }
    let mut found = Params::new();
    found.insert("categories".to_owned(), json!([]));
    found.insert("estimated_total".to_owned(), 0.into());
    if let Some(row) = row
        && is_true(&prompt)
    {
        let tools = "agent.tool_snapshot:pinned_tool_defs";
        let tools = store.made_by(tools, [row.child("tool_pin").await?]).await?;
        let measure = store.other("agent.context_breakdown:stored_context_breakdown");
        let named = json!({"replay": replay});
        found = measure
            .call_named("", (prompt, tools, lines), named)
            .await?;
    }
    let anchor = settings_of(row).await?.remove("_usage_anchor");
    let last = "agent.usage_anchor:anchored_reading";
    let last: Option<Tuple<(Value, Value)>> = store.function(last, (lines, anchor)).await?;
    let number = |name: &str| usage.get(name).map_or(0, whole);
    let get = |name: &str| usage.get(name).cloned().unwrap_or_default();
    let (used, source) = match last {
        Some(last) => last.items,
        None => (number("context_used").into(), get("context_source")),
    };
    let generation = "agent.prompt_cache_clock:current_generation";
    let generation = store.function::<Value>(generation, (store.part("usage").await?, id));
    let named = json!({
        "session_id": id, "generation": generation.await?, "saved_route": saved_route(row).await?,
    });
    let cache = store.other("agent.prompt_cache_clock:stored_cache_window");
    let cache: Value = cache.call_named("", [clock], named).await?;
    let is_guess = is_true(&get("context_estimated")) || source == "provider_usage_plus_estimate";
    let source = text(&source);
    let source = if source.is_empty() {
        "provider_usage"
    } else {
        &source
    };
    let numbers = json!({
        "context_max": number("context_max"), "context_percent": number("context_percent"), "context_used": used,
        "context_estimated": is_guess, "context_source": source, "model": text(&get("model")), "prompt_cache": cache,
    });
    found.extend(numbers.as_object().cloned().unwrap_or_default());
    Ok(found)
}

/// How full the memory is, for a chat without an agent. The storage has the number of the tokens, but not the size of
/// the memory.
fn gauge(found: &Params, size: i64) -> Params {
    let number = |name: &str| found.get(name).map_or(0, whole);
    let source = found.get("context_source").and_then(Value::as_str);
    let source = source.filter(|source| {
        number("context_used") != 0
            && ["provider_usage", "provider_usage_plus_estimate"].contains(source)
    });
    let used = if source.is_some() {
        number("context_used")
    } else {
        number("estimated_total")
    };
    if number("context_max") != 0 || used == 0 || size == 0 {
        return Params::new();
    }
    let used = used.min(size);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the number is from 0 to 100"
    )]
    let part = percent(used, size).round_ties_even().clamp(0.0, 100.0) as i64;
    let gauge = json!({
        "context_max": size, "context_percent": part, "context_used": used,
        "context_estimated": source != Some("provider_usage"), "context_source": source.unwrap_or("local_estimate"),
    });
    gauge.as_object().cloned().unwrap_or_default()
}

/// The provider, the address and the model that the row of a chat has.
async fn saved_route(row: Option<&Live<'_>>) -> Step<Tuple<[Value; 3]>> {
    let items = match row {
        Some(row) => {
            let mut settings = settings_of(Some(row)).await?;
            let mut take = |name| settings.remove(name).unwrap_or_default();
            [
                take("provider"),
                take("base_url"),
                row.field("model").await?,
            ]
        }
        None => Default::default(),
    };
    Ok(Tuple { items })
}

/// All that the picture reads from the agent apart from the messages, as a tuple in Python.
async fn marks(any: &Live<'_>, agent: Option<&Live<'_>>) -> Step<Value> {
    let (mut compressor, mut tools) = (None, 0);
    if let Some(agent) = agent {
        compressor = agent.child("context_compressor").await?;
        if let Some(all) = agent.child("tools").await? {
            tools = all.length().await?;
        }
    }
    let get = |thing: Value, name: &str| {
        let args = (thing, name, Value::Null);
        new("builtins:getattr", args, json!({}))
    };
    let of_agent = |name| get(json!(agent), name);
    let of_compressor = |name| get(json!(compressor), name);
    let text = |name| new("builtins:repr", [of_agent(name)], json!({}));
    let items = [
        of_agent("model"),
        of_agent("provider"),
        tools.into(),
        of_compressor("context_length"),
        of_compressor("last_prompt_tokens"),
        of_compressor("compression_count"),
        of_compressor("awaiting_real_usage_after_compression"),
        text("_turn_base_usage_anchor"),
        text("_usage_anchor"),
    ];
    let items = Tuple { items };
    Ok(json!(
        any.other("builtins:tuple").part_of("", [items]).await?
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::gauge;

    #[test]
    fn a_sleeping_chat_shows_how_full_it_is() {
        let of = |found: Value, size| Value::from(gauge(found.as_object().unwrap(), size));
        let measured = json!({
            "context_used": 250, "context_source": "provider_usage", "estimated_total": 9,
        });
        let expected = json!({
            "context_max": 1000, "context_percent": 25, "context_used": 250, "context_estimated": false,
            "context_source": "provider_usage",
        });
        assert_eq!(of(measured.clone(), 1000), expected);
        assert_eq!(of(measured, 0), json!({}));
        let guessed = json!({"context_used": 7, "context_source": null, "estimated_total": 2000});
        let expected = json!({
            "context_max": 1000, "context_percent": 100, "context_used": 1000, "context_estimated": true,
            "context_source": "local_estimate",
        });
        assert_eq!(of(guessed, 1000), expected);
        let known = json!({"context_max": 5, "estimated_total": 2000});
        assert_eq!(of(known, 1000), json!({}));
    }
}
