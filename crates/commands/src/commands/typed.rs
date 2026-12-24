//! The commands that a person types in a client of this computer, such as the terminal or the desktop app.
//!
//! The gateway does the same work as for a chat app. When a command makes a message for the agent, the client gets the
//! message and sends it, because the client has the id of its message.

mod observers;
mod verdict;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use self::{
    observers::Observed,
    verdict::{Verdict, hint, verdict},
};
use super::{
    command::text,
    history::{is_history, read_only},
    loose::to_text,
    step::{Explain, Step, except, refusal, wrong},
};
use crate::{
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Record, Tuple, is_true},
    },
};

pub(super) const OF_OBSERVERS: &[Rule] = observers::RULES;

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_commands:_session_workspace", |call| {
        let runner = Live::argument(&call, "runner");
        let source = Live::argument(&call, "source");
        in_folder(&runner, &source, call.give::<Value>(Value::Null)).await
    }),
    function!("gateway.session_commands:command_verdict", |call| {
        let (name, arg): (String, String) = (call.get("name")?, call.get("arg")?);
        verdict(&name, &arg).map(Verdict::name)
    }),
    function!("gateway.session_commands:execute_command", |call| {
        let client = Live::argument(&call, "connection");
        execute(&client, call.get("params")?, call.get("dispatch")?).await
    })
    .in_step(),
    function!("gateway.session_commands:observe_command", |call| {
        let client = Live::argument(&call, "connection");
        observe(&client, call.get("params")?).await
    })
    .in_step(),
    function!("gateway.session_commands:_command_files", |call| {
        let authority = Live::argument(&call, "authority");
        let (name, params) = (call.get::<String>("canonical")?, call.get("params")?);
        let files = files(&authority, &params, &name, call.get("registered")?).await;
        files.map(|files| {
            let pairs = files.into_iter().map(|items| Tuple { items });
            json!(pairs.collect::<Vec<_>>())
        })
    })
    .in_step(),
    function!(RESOLVE, |call| {
        let (home, name) = (Live::argument(&call, "home"), call.get("name")?);
        let scope = home.other(PROFILE);
        let find = without_alias(&home, name, call.get("arg")?);
        let found = scope.within("", [&home], find).await;
        found.map(|items| json!(Tuple { items }))
    }),
    function!(LOOK_UP, |call| {
        let (home, name) = (Live::argument(&call, "home"), call.get("name")?);
        let find = added(&home, name);
        home.other(PROFILE).within("", [&home], find).await
    }),
    function!(BUILD, |call| {
        let home = Live::argument(&call, "home");
        let (runner, source) = (home.given("runner"), home.given("source"));
        let build = skill(&home, call.get("name")?, call.get("arg")?);
        let build = in_folder(&runner, &source, build);
        home.other(PROFILE).within("", [&home], build).await
    }),
    function!(BEFORE, |call| {
        let command = Observed {
            authority: Live::argument(&call, "authority"),
            chat: Live::argument(&call, "ref"),
            canonical: call.get("canonical")?,
            alias: call.get("alias")?,
            arg: call.get("arg")?,
        };
        let fired = Live::argument(&call, "fired");
        once(&command, &fired).await.map(|()| Value::Null)
    })
    .in_step(),
];

const RESOLVE: &str = "gateway.session_commands:execute_command.<locals>.resolve";
const LOOK_UP: &str = "gateway.session_commands:execute_command.<locals>.lookup";
const BUILD: &str = "gateway.session_commands:execute_command.<locals>.build";
const BEFORE: &str = "gateway.session_commands:execute_command.<locals>.before";
/// The settings and the files of one profile, for the time of a call.
pub(super) const PROFILE: &str = "gateway.run:_profile_runtime_scope";

/// The first word and the rest.
fn two(text: &str) -> (String, String) {
    let text = strip(text);
    let first = text.split(crate::python::is_space).next();
    let first = first.unwrap_or_default();
    (first.to_owned(), strip(&text[first.len()..]).to_owned())
}

/// The name of the command without its slash, and what the person wrote after it.
fn parse(params: &Map<String, Value>, is_dispatch: bool) -> Step<(String, String)> {
    let allowed: &[&str] = if is_dispatch {
        &["session_id", "profile", "name", "arg"]
    } else {
        &[
            "session_id",
            "profile",
            "command",
            "ask_owner",
            "attachments",
        ]
    };
    let is_good = |(name, value): (&String, &Value)| {
        allowed.contains(&name.as_str()) && (name == "attachments" || super::loose::is_text(value))
    };
    let get = |name: &str| params.get(name).and_then(Value::as_str).unwrap_or_default();
    let typed = get(if is_dispatch { "name" } else { "command" });
    let (name, rest) = two(strip(typed).trim_start_matches('/'));
    if !params.iter().all(is_good) || name.is_empty() || (is_dispatch && !rest.is_empty()) {
        return Err(refusal("invalid_params"));
    }
    let arg = if is_dispatch {
        get("arg").to_owned()
    } else {
        rest
    };
    Ok((name, arg))
}

/// The command behind a short name that the person made in the settings.
async fn without_alias(
    any: &Live<'_>,
    mut name: String,
    mut arg: String,
) -> Step<(String, String)> {
    let quick = quick_commands(any).await?;
    let mut seen = Vec::new();
    loop {
        // A name of Hermes always wins, also one that Hermes does not use any more.
        let of_hermes = [
            "hermes_cli.commands:resolve_command",
            "hermes_cli.commands:retired_command",
        ];
        for find in of_hermes {
            if any.made_by(find, [&name]).await?.is_some() {
                return Ok((name, arg));
            }
        }
        let Some(key) = quick_key(any, &quick, &name).await? else {
            return Ok((name, arg));
        };
        if seen.contains(&key) {
            return Err(refusal("invalid_params"));
        }
        seen.push(key.clone());
        let entry = &quick[key.as_str()];
        name = key;
        match entry["type"].as_str() {
            Some("exec") => return Ok((name, arg)),
            Some("alias") => {}
            _ => return Err(refusal("unsupported_command")),
        }
        let target = entry["target"].as_str().map_or_default(strip);
        if target.is_empty() {
            return Err(refusal("invalid_params"));
        }
        let (first, mut rest) = two(target.trim_start_matches('/'));
        if !rest.is_empty() && !arg.is_empty() {
            rest.push(' ');
        }
        (name, arg) = (first, rest + &arg);
    }
}

async fn quick_commands(any: &Live<'_>) -> Step<Value> {
    let load = "gateway.run:_load_gateway_config";
    let settings: Value = any.function(load, ()).await?;
    let quick = settings
        .get("quick_commands")
        .filter(|quick| is_true(quick));
    Ok(quick.cloned().unwrap_or_else(|| json!({})))
}

async fn quick_key(any: &Live<'_>, quick: &Value, name: &str) -> Step<Option<String>> {
    let find = "hermes_cli.commands:registered_command_key";
    any.function(find, (quick, name)).await
}

/// A command that is not of Hermes: a line for the shell from the settings, or a command of a plugin.
#[derive(Deserialize)]
#[serde(from = "Tuple<(String, String)>")]
enum Added {
    Shell(String),
    Plugin(String),
}

impl From<Tuple<(String, String)>> for Added {
    fn from(parts: Tuple<(String, String)>) -> Self {
        let (kind, text) = parts.items;
        if kind == "exec" {
            Self::Shell(text)
        } else {
            Self::Plugin(text)
        }
    }
}

async fn added(any: &Live<'_>, name: String) -> Step<Value> {
    let quick = quick_commands(any).await?;
    let entry = quick_key(any, &quick, &name).await?;
    let entry = entry.and_then(|key| quick.get(key.as_str()));
    if let Some(entry) = entry
        && entry["type"] == "exec"
    {
        let items = ("exec", super::loose::text(&entry["command"]));
        return Ok(json!(Tuple { items }));
    }
    let find = "hermes_cli.plugins:registered_plugin_command";
    let found: Value = any.function(find, [name]).await?;
    if !is_true(&found) {
        return Ok(Value::Null);
    }
    let items = ("plugin", found);
    Ok(json!(Tuple { items }))
}

/// Does the work in the folder of the chat and with its rules for the terminal.
async fn in_folder<T>(
    runner: &Live<'_>,
    source: &Live<'_>,
    work: impl Future<Output = Step<T>>,
) -> Step<T> {
    let policy = "gateway.session_policy:policy_for_source";
    let policy = source.made_by(policy, (runner, source)).await?;
    let Some(policy) = policy else {
        return work.await;
    };
    let folder = policy.child("cwd").await?;
    let folder = source.made_by("agent.runtime_cwd:set_session_cwd", [folder]);
    let folder = folder.await?;
    let owner = "gateway.session_authorities:active_authority";
    let owner = match source.made_by(owner, [runner]).await? {
        Some(owner) => owner.known_field::<Value>("profile_id").await?,
        None => None,
    };
    let terminal: String = policy.field("terminal_json").await?;
    let terminal: Value = source.function("json:loads", [terminal]).await?;
    let bind = source.other("agent.runtime_scope:bind_terminal_policy");
    let named = json!({"profile_home": owner});
    let terminal = bind.make_named("", [terminal], named).await?;
    let done = work.await;
    let reset = "terminal_backends.terminal_scope:reset_terminal_scope";
    source.function::<Value>(reset, [terminal]).await?;
    let reset = "agent.runtime_cwd:reset_session_cwd";
    source.function::<Value>(reset, [folder]).await?;
    done
}

/// The text of many skills, their names, and the names that nobody knows.
type Stacked = Tuple<(Value, Vec<String>, Vec<String>)>;

/// A skill, with its text for the agent. The client sends it.
async fn skill(any: &Live<'_>, name: String, arg: String) -> Step<Value> {
    let of_skills = |function: &str| any.other(&format!("agent.skill_commands:{function}"));
    let route: Value = any.given("route").field("").await?;
    let skills = of_skills("get_interactive_skill_commands");
    let skills = skills.part_of("", ()).await?;
    let key: Option<String> = of_skills("resolve_slash_key")
        .call("", (name, &skills))
        .await?;
    let key = key.ok_or_else(|| refusal("unsupported_command"))?;
    let split = of_skills("split_stacked_skill_commands");
    let split = split.call_named("", [&arg], json!({"interactive": true}));
    let Tuple {
        items: (more, instruction),
    }: Tuple<(Vec<String>, String)> = split.await?;
    let of_chat = json!({"task_id": route});
    let stacked: Option<Stacked> = if more.is_empty() {
        None
    } else {
        let mut keys = vec![key.clone()];
        keys.extend(more);
        let build = of_skills("build_stacked_skill_invocation_message");
        let args = (keys, instruction);
        build.call_named("", args, of_chat.clone()).await?
    };
    let (message, names, missing) = if let Some(Tuple { items }) = stacked {
        (items.0, json!(items.1.join(", ")), items.2)
    } else {
        let build = of_skills("build_skill_invocation_message");
        let message = build.call_named("", (&key, &arg), of_chat).await?;
        let skill = skills.part_of("__getitem__", [&key]).await?;
        let name: Value = skill.call("__getitem__", ["name"]).await?;
        (message, name, Vec::new())
    };
    if !is_true(&message) {
        return Err(refusal("command_unavailable"));
    }
    let show = any.other("session_rules.turns:describe_skill_invocation");
    let show = show.call_named::<Value>("", [&message], json!({"separator": " "}));
    let mut reply = json!({
        "type": "skill", "name": names, "message": message, "display": show.await?,
    });
    if !missing.is_empty() {
        let names = json!({"names": missing.join(", ")});
        reply["notice"] = text(any, "cli.skills.skipped_missing", names).await?.into();
    }
    Ok(reply)
}

/// Tells the plugins, but not twice.
async fn once(command: &Observed<'_>, fired: &Live<'_>) -> Step<()> {
    if fired.is_true().await? {
        return Ok(());
    }
    let name = [&command.canonical];
    fired.call::<Value>("append", name).await?;
    let tell = "gateway.session_commands:_pre_command_before";
    let args = (
        &command.authority,
        &command.chat,
        &command.canonical,
        &command.alias,
        &command.arg,
    );
    command.authority.function::<Value>(tell, args).await?;
    Ok(())
}

/// Refuses a client that names another profile.
async fn check_profile(home: &Live<'_>, params: &Map<String, Value>) -> Step<()> {
    let Some(profile) = params.get("profile").filter(|profile| is_true(profile)) else {
        return Ok(());
    };
    let check = "hermes_cli.profiles:profile_matches_home";
    if is_true(&home.function(check, (profile, home)).await?) {
        Ok(())
    } else {
        Err(refusal("profile_mismatch"))
    }
}

/// `command.observe`: a command that the client runs itself. The plugins hear of it here.
async fn observe(client: &Live<'_>, params: Map<String, Value>) -> Step<Value> {
    let authority = client.part("authority").await?;
    let chat = client.given("ref");
    let actor = client.child("actor").await?;
    let args = (actor, &chat, "session:read");
    authority.call::<Value>("authorize", args).await?;
    let (name, arg) = parse(&params, true)?;
    let home: Value = authority.field("profile_id").await?;
    let home = client.other("pathlib:Path").part_of("", [home]).await?;
    check_profile(&home, &params).await?;
    let find = "hermes_cli.commands:resolve_command";
    let Some(definition) = client.made_by(find, [&name]).await? else {
        return Err(refusal("unsupported_command"));
    };
    let canonical: String = definition.field("name").await?;
    let queue = client.other("gateway.session_commands:_pre_command");
    let args = (authority, chat, canonical, name.to_lowercase(), arg);
    let task = queue.later("", args).await?;
    Ok(json!({"queued": task.is_some()}))
}

/// The files of a command, as pairs of a path and a type. They are copies that nobody changes any more.
async fn files(
    authority: &Live<'_>,
    params: &Map<String, Value>,
    name: &str,
    is_known: bool,
) -> Step<Vec<(String, Value)>> {
    let Some(files) = params.get("attachments").filter(|files| !files.is_null()) else {
        return Ok(Vec::new());
    };
    if !is_known || !verdict::takes_files(name) {
        let why = format!("/{name} does not take attachments");
        return Err(wrong("attachments").explain(why));
    }
    if files.as_array().is_some_and(Vec::is_empty) {
        return Ok(Vec::new());
    }
    let keep = "gateway.session_busy_controls:steer_attachments";
    let kept = authority
        .other(keep)
        .part_of("", (authority, files))
        .await?;
    let paths: Vec<String> = kept.value(0).await?;
    let types: Vec<Value> = kept.value(1).await?;
    Ok(paths.into_iter().zip(types).collect())
}

fn report(output: impl Into<Value>) -> Value {
    json!({"type": "exec", "output": output.into()})
}

/// What a command wrote besides its answer.
#[derive(Deserialize)]
struct Sink {
    notices: Vec<String>,
    prompt: Option<String>,
    goal_resume: Value,
    display: Option<String>,
    attachments_used: Value,
}

/// A command and the chat in which the person typed it.
struct Typed<'a> {
    client: &'a Live<'a>,
    authority: Live<'a>,
    actor: Option<Live<'a>>,
    chat: Live<'a>,
    id: Value,
    runner: Live<'a>,
    home: Live<'a>,
    /// The chat as the gateway has it now.
    live: Live<'a>,
    name: String,
    arg: String,
    params: Map<String, Value>,
    /// Tells the plugins.
    before: Option<Live<'a>>,
}

/// A command of Hermes.
struct Known<'a> {
    definition: Live<'a>,
    name: String,
    verdict: Verdict,
}

async fn execute(client: &Live<'_>, params: Map<String, Value>, is_dispatch: bool) -> Step<Value> {
    let authority = client.part("authority").await?;
    let chat = client.given("ref");
    let actor = client.child("actor").await?;
    let args = (&actor, &chat, "session:read");
    authority.call::<Value>("authorize", args).await?;
    let (name, arg) = parse(&params, is_dispatch)?;
    let home: Value = authority.field("profile_id").await?;
    let home = client.other("pathlib:Path").part_of("", [home]).await?;
    check_profile(&home, &params).await?;
    let known = json!({"home": home, "name": name, "arg": arg});
    let resolve = client.callback(RESOLVE, known, &[]).await?;
    let found = client.function("asyncio:to_thread", [resolve]).await?;
    let Tuple { items: (name, arg) }: Tuple<(String, String)> = found;
    let notice = "hermes_cli.commands:retired_command_notice";
    let notice: Value = client.function(notice, [&name]).await?;
    if !notice.is_null() {
        return Ok(report(notice));
    }
    let find = "hermes_cli.commands:resolve_command";
    let known = match client.made_by(find, [&name]).await? {
        Some(definition) => {
            let name: String = definition.field("name").await?;
            let verdict = verdict(&name, &arg)?;
            Some(Known {
                definition,
                name,
                verdict,
            })
        }
        None => None,
    };
    let id: Value = chat.field("session_id").await?;
    let open = authority.part("sessions").await?;
    let live = open.part_of("__getitem__", [&id]).await?;
    let canonical = known.as_ref().map_or(&name, |known| &known.name);
    let fired = client.other("builtins:list").part_of("", ()).await?;
    let before = json!({
        "authority": authority, "ref": chat, "canonical": canonical,
        "alias": name.to_lowercase(), "arg": arg, "fired": fired,
    });
    let typed = Typed {
        client,
        runner: authority.part("runner").await?,
        before: client.callback(BEFORE, before, &[]).await?,
        authority,
        actor,
        chat,
        id,
        home,
        live,
        name,
        arg,
        params,
    };
    match known {
        Some(known) => typed.of_hermes(known).await,
        None => typed.of_others().await,
    }
}

impl<'a> Typed<'a> {
    /// Stops when the person may not do this, or when the chat is only open for reading.
    async fn check(&self, capability: &str, known: Option<&Known<'_>>) -> Step<()> {
        let args = (&self.actor, &self.chat, capability);
        self.authority.call::<Value>("authorize", args).await?;
        if let Some(known) = known {
            self.check_verdict(known).await?;
        }
        if is_history(&self.live).await? {
            return Err(read_only());
        }
        if !self.is_local().await? {
            return Err(refusal("permission_denied"));
        }
        if capability != "session:read" {
            let check = "_require_admission_open";
            self.authority.call::<Value>(check, ()).await?;
        }
        Ok(())
    }

    async fn is_local(&self) -> Step<bool> {
        let check = "gateway.session_local:authorize_local_source";
        let source = self.live.child("source").await?;
        let allowed: Value = self.client.function(check, (&self.runner, source)).await?;
        Ok(allowed == true)
    }

    async fn check_verdict(&self, known: &Known<'_>) -> Step<()> {
        let mut is_refused = known.verdict == Verdict::Refused;
        if known.verdict == Verdict::Control && verdict::is_of_owner(&known.name) {
            // A job can take long, and a client that shows the chat waits for one answer after the other.
            let watched = self.client.part("subscriptions").await?;
            is_refused = watched.call("__contains__", [&self.id]).await?;
        }
        if !is_refused {
            return Ok(());
        }
        let is_only_for_apps = known.definition.field::<Value>("gateway_only").await?;
        let hint = hint(&known.name, &self.arg, is_true(&is_only_for_apps));
        Err(refusal("unsupported_command").explain(hint))
    }

    /// Whether the agent has nothing to do in this chat.
    async fn is_idle(&self) -> Step<bool> {
        let handle = self.authority.part_of("_handle", [&self.chat]).await?;
        Ok(handle.field::<Value>("execution_state").await? == "idle")
    }

    async fn tell_plugins(&self) -> Step<()> {
        if let Some(before) = &self.before {
            before.call::<Value>("", ()).await?;
        }
        Ok(())
    }

    /// Does the work with the settings of the profile and in the folder of the chat.
    async fn in_chat<T>(&self, work: impl Future<Output = Step<T>>) -> Step<T> {
        let scope = self.client.other(PROFILE);
        let source = self.live.part("source").await?;
        let work = in_folder(&self.runner, &source, work);
        scope.within("", [&self.home], work).await
    }

    /// `/status` and `/context` in the terminal have their own texts.
    async fn of_terminal(&self, known: &Known<'_>) -> Step<Option<Value>> {
        if !self.is_local().await? {
            return Ok(None);
        }
        let policy = "gateway.session_policy:policy_for_source";
        let source = self.live.part("source").await?;
        let policy = self.client.made_by(policy, (&self.runner, source)).await?;
        let find = "gateway.session_tui_reads:tui_read";
        let render = (&policy, &known.name, &self.arg);
        let Some(render) = self.client.made_by(find, render).await? else {
            return Ok(None);
        };
        let args = (&self.actor, &self.chat, "session:read");
        self.authority.call::<Value>("authorize", args).await?;
        self.tell_plugins().await?;
        let read = "gateway.session_tui_reads:run_tui_read";
        let args = (
            &self.authority,
            &self.chat,
            &self.live,
            policy,
            render,
            &self.arg,
        );
        self.client.function(read, args).await
    }

    async fn of_hermes(self, known: Known<'_>) -> Step<Value> {
        let shown = self
            .of_terminal(&known)
            .await?
            .filter(|shown| !shown.is_null());
        if let Some(shown) = shown {
            return Ok(shown);
        }
        let name = known.name.as_str();
        let capability = match known.verdict {
            Verdict::Read => "session:read",
            _ if verdict::is_approval(name) => "session:approve",
            _ => "session:control",
        };
        self.check(capability, Some(&known)).await?;
        // A wrong file stops the command before a plugin hears of it.
        let files = files(&self.authority, &self.params, name, true).await?;
        let of_owner = verdict::is_of_owner(name);
        if verdict::is_report(name) || of_owner || self.is_idle().await? {
            self.tell_plugins().await?;
        }
        if verdict::is_report(name) {
            let read = "gateway.session_info_reads:run_info_read";
            let args = (&self.authority, &self.live, name);
            return self.client.function(read, args).await;
        }
        if of_owner {
            let run = "gateway.session_cron_commands:run_cron";
            return self
                .client
                .function(run, (&self.authority, &self.arg))
                .await;
        }
        self.run(&known, files).await
    }

    /// The message of the person, as a chat app gives it.
    async fn event(&self, typed: &str, files: Vec<(String, Value)>) -> Step<Live<'a>> {
        let source = self.live.child("source").await?;
        let mut named = json!({"text": typed, "source": source});
        if !files.is_empty() {
            let kind = "gateway.platforms.event:MessageType.DOCUMENT";
            let (paths, kinds): (Vec<_>, Vec<_>) = files.into_iter().unzip();
            named["message_type"] = json!(self.client.other(kind));
            named["media_urls"] = json!(paths);
            named["media_types"] = json!(kinds);
        }
        let make = self.client.other("gateway.platforms.base:MessageEvent");
        make.part_of_named("", (), named).await
    }

    /// Runs the command as in a chat app, and gives the client all that it wrote.
    async fn run(&self, known: &Known<'_>, files: Vec<(String, Value)>) -> Step<Value> {
        let name = known.name.as_str();
        let space = if self.arg.is_empty() { "" } else { " " };
        let typed = format!("/{name}{space}{}", self.arg);
        let event = self.event(&typed, files).await?;
        let sink = self.client.other("gateway.session_command_sink:capture");
        let work = async {
            let scope = sink.open("", (), json!({})).await?;
            let sink = scope.object()?;
            let done = self.accepting(self.answer(known, &event)).await;
            let sink = sink.field::<Record<Sink>>("").await;
            let done = done.and_then(|done| Ok((done, sink?.fields)));
            scope.leave(done).await
        };
        let ((output, prompt), sink) = Box::pin(self.in_chat(work)).await?;
        if verdict::is_approval(name) {
            self.show_answered().await?;
        }
        if verdict::is_automation(name) {
            let publish = "gateway.session_control_actions:publish";
            let args = (&self.authority, &self.id);
            self.client.function::<Value>(publish, args).await?;
        }
        let prompt = prompt.or(sink.prompt);
        let mut lines = sink.notices;
        if let Some(prompt) = prompt.filter(|prompt| !prompt.is_empty()) {
            lines.push(said(output.as_ref(), false).await?);
            let display = sink.display.filter(|display| !display.is_empty());
            let mut reply = json!({
                "type": "send", "message": prompt, "display": display.unwrap_or(typed),
            });
            if is_true(&sink.goal_resume) {
                reply["goal_resume"] = sink.goal_resume;
            }
            let notice = joined(&lines);
            if !notice.is_empty() {
                reply["notice"] = notice.into();
            }
            return Ok(reply);
        }
        lines.push(said(output.as_ref(), true).await?);
        let mut reply = report(joined(&lines));
        if verdict::takes_files(name) {
            reply["attachments_used"] = sink.attachments_used;
        }
        Ok(reply)
    }

    /// Does the work, and the plugins hear of a command only when the agent that works now takes it.
    async fn accepting<T>(&self, work: impl Future<Output = Step<T>>) -> Step<T> {
        let accepted = self.client.other("gateway.run_busy:BUSY_ACCEPTED");
        let token = accepted.make("set", [&self.before]).await?;
        let done = work.await;
        accepted.call::<Value>("reset", [token]).await?;
        done
    }

    /// `(answer, message for the agent)`.
    async fn answer(
        &self,
        known: &Known<'_>,
        event: &Live<'a>,
    ) -> Step<(Option<Live<'a>>, Option<String>)> {
        let (runner, name) = (&self.runner, known.name.as_str());
        let source = self.live.child("source").await?;
        let route: Value = self.live.field("route").await?;
        if !self.is_idle().await? {
            let run = "_dispatch_busy_slash_command";
            let args = (event, &known.definition, route, source);
            return Ok((runner.make(run, args).await?, None));
        }
        // It does nothing when the plugins know it already.
        self.tell_plugins().await?;
        if verdict::is_prompt(name) {
            let run = format!("_hm_cmd_{}", name.replace('-', "_"));
            let done = runner.part_of(&run, (event, source, route)).await?;
            let is_done: Value = done.value(0).await?;
            let prompt: Option<String> = if is_true(&is_done) {
                None
            } else {
                event.field("text").await?
            };
            return Ok((done.item(1).await?, prompt));
        }
        if name == "reasoning" {
            let parse = "gateway.run_config_loaders:GatewayConfigLoadersMixin._parse_reasoning_command_args";
            let level = self.client.other(parse).part_of("", [&self.arg]).await?;
            let commit = "gateway.session_setting_commands:commit_reasoning_command";
            let args = (
                &self.authority,
                &self.actor,
                &self.chat,
                level.value::<Value>(0).await?,
                level.value::<Value>(1).await?,
            );
            self.client.function::<Value>(commit, args).await?;
        }
        let names = Tuple { items: [name] };
        let handlers = runner.part_of("_command_handler_table", [names]).await?;
        let handler = handlers.part_of("__getitem__", [name]).await?;
        Ok((handler.make("", [event]).await?, None))
    }

    /// All clients see that the question has its answer.
    async fn show_answered(&self) -> Step<()> {
        let handle = self.authority.part_of("_handle", [&self.chat]).await?;
        let state: Value = handle.field("execution_state").await?;
        let turn: Option<Value> = if state == "running" {
            Some(handle.field("execution_generation").await?)
        } else {
            None
        };
        let show = self
            .live
            .call::<Value>("controls.snapshot", (&self.id, turn));
        show.await.map(|_| ())
    }

    /// A command from the settings or from a plugin. Another name can be a skill.
    async fn of_others(self) -> Step<Value> {
        let known = json!({"home": self.home, "name": self.name});
        let look_up = self.client.callback(LOOK_UP, known, &[]).await?;
        let to_thread = "asyncio:to_thread";
        let added: Option<Added> = self.client.function(to_thread, [look_up]).await?;
        let capability = if added.is_some() {
            "session:control"
        } else {
            "session:submit"
        };
        self.check(capability, None).await?;
        files(&self.authority, &self.params, &self.name, false).await?;
        let source = self.live.child("source").await?;
        let Some(added) = added else {
            let route: Value = self.live.field("route").await?;
            let known = json!({
                "home": self.home, "runner": self.runner, "source": source, "name": self.name,
                "arg": self.arg, "route": route,
            });
            let build = self.client.callback(BUILD, known, &[]).await?;
            return self.client.function(to_thread, [build]).await;
        };
        let owner = self.params.get("ask_owner").and_then(Value::as_str);
        let owner = owner.filter(|owner| !owner.is_empty());
        let choices = "gateway.plugin_command_choice:viewer_choices";
        let choices = self.client.other(choices);
        let args = (&self.live, &self.id, owner);
        let work = async {
            match added {
                Added::Shell(line) => self.shell(&line).await,
                Added::Plugin(name) => self.plugin(&name).await,
            }
        };
        let output = self.in_chat(choices.within("", args, work)).await?;
        Ok(report(said(output.as_ref(), true).await?))
    }

    /// A line for the shell. It runs in the folder of the chat, and never in the folder of the gateway.
    async fn shell(&self, line: &str) -> Step<Option<Live<'a>>> {
        if line.is_empty() {
            let named = json!({"command": self.name});
            let make = self.client.other("agent.i18n:t");
            let key = "gateway.quick_command.no_command";
            return make.make_named("", [key], named).await;
        }
        let source = self.live.child("source").await?;
        // The list of the allowed commands has small letters.
        let args = (&source, self.name.to_lowercase());
        let refused = self.runner.make("_check_slash_access", args).await?;
        if let Some(refused) = refused
            && refused.is_true().await?
        {
            return Ok(Some(refused));
        }
        let policy = "gateway.session_policy:policy_for_source";
        let policy = self.client.made_by(policy, (&self.runner, source)).await?;
        let folder: Option<Value> = match policy {
            Some(policy) => policy.known_field("cwd").await?,
            None => None,
        };
        let folder = folder.filter(is_true);
        let is_there = async {
            let is_folder = self.client.other("os:path.isdir");
            let args = (is_folder, &folder);
            self.client
                .function::<bool>("asyncio:to_thread", args)
                .await
        };
        if folder.is_none() || !is_there.await? {
            return Err(refusal("cwd_unavailable"));
        }
        let run = "_hm_run_exec_quick_command";
        let args = (&self.name, line);
        let named = json!({"cwd": folder});
        self.runner.make_named(run, args, named).await
    }

    async fn plugin(&self, registered: &str) -> Step<Option<Live<'a>>> {
        let find = "hermes_cli.plugins:get_plugin_command_handler";
        let Some(handler) = self.client.made_by(find, [registered]).await? else {
            return Err(refusal("unsupported_command"));
        };
        let space = if self.arg.is_empty() { "" } else { " " };
        let typed = format!("/{}{space}{}", self.name, self.arg);
        let event = self.event(&typed, Vec::new()).await?;
        // With the entry of the chat, a job that the plugin starts belongs to this chat.
        let find = "session_store.lookup_by_session_key";
        let find = self.runner.part(find).await?;
        let route: Value = self.live.field("route").await?;
        let entry = self.client.made_by("asyncio:to_thread", (find, route));
        let entry = entry.await?;
        let source = self.live.child("source").await?;
        let run = "_hm_run_plugin_handler";
        let args = (handler, event, source, entry);
        let named = json!({"args": self.arg});
        let error = match except(self.runner.make_named(run, args, named).await)? {
            Ok(output) => return Ok(output),
            Err(error) => error,
        };
        let why = error.text();
        tracing::warn!("Plugin command dispatch failed: {why}");
        let why = if why.is_empty() {
            error.class_name().to_owned()
        } else {
            why
        };
        let make = self.client.other("agent.i18n:t");
        let key = "cli.plugin.command_error";
        make.make_named("", [key], json!({"error": why})).await
    }
}

/// The lines that are not empty.
fn joined(lines: &[String]) -> String {
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let lines: Vec<&str> = lines.into_iter().filter(|line| !line.is_empty()).collect();
    lines.join("\n")
}

/// The answer of a command as text. Some answers are an object with a `text`.
async fn said(output: Option<&Live<'_>>, has_text: bool) -> Step<String> {
    let Some(output) = output else {
        return Ok(String::new());
    };
    let value: Value = if has_text {
        let args = (output, "text", output);
        output.function("builtins:getattr", args).await?
    } else {
        output.field("").await?
    };
    if value.is_object() || value.is_array() {
        return if output.is_true().await? {
            output.function("builtins:str", [output]).await
        } else {
            Ok(String::new())
        };
    }
    Ok(if is_true(&value) {
        to_text(&value)
    } else {
        String::new()
    })
}
