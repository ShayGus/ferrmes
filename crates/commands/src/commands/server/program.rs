//! The requests of a terminal that run a program of Hermes or show its settings: `cli.exec`, `/config`, and the name of
//! a command.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    super::{
        loose::to_text,
        step::{Step, new, read},
    },
    Request, whole,
};
use crate::{
    python::{class_name, first_letters, str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::inner,
        values::{Plain, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_tools:_tools_mod", |call| {
        let module: String = call.get("module")?;
        let load = Live::name(&call, "importlib:import_module");
        load.make("", [module]).await
    }),
    function!("tui_gateway.methods_tools:_capture_run_kwargs", |call| {
        let seconds: Value = call.get("timeout")?;
        options(&Live::argument(&call, "timeout"), &seconds).await
    }),
    function!("tui_gateway.methods_tools:_captured_exec", |call| {
        let program = Program {
            command: json!(Live::argument(&call, "cmd")),
            seconds: call.get("timeout")?,
            has_shell: call.get("shell")?,
            env: json!(Live::optional(&call, "env")),
            too_late: call.get::<Tuple<_>>("timeout_err")?.items,
            fails: call.get("fail_code")?,
        };
        let answer = Live::argument(&call, "on_result");
        let id: Value = call.get("rid")?;
        match program.run(&answer).await {
            Ok(done) => match answer.make("", [done]).await {
                Ok(answer) => Ok(json!(answer)),
                Err(error) => program.refusal(&id, error),
            },
            Err(error) => program.refusal(&id, error),
        }
    }),
    function!("tui_gateway.methods_tools:_joined_output", |call| {
        written(&Live::argument(&call, "r")).await
    }),
    function!("tui_gateway.methods_tools:_.cli.exec", |call| {
        run_hermes(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_tools:_.command.resolve", |call| {
        find_command(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_tools:_.config.show", |call| {
        settings(&Request::of(&call)?).await
    }),
    inner!(
        "tui_gateway.methods_tools:_session_home_scope",
        |call, cwd: Value, profile: Value| async { in_home(call, cwd, &profile).await }
    ),
];

/// A program that a request runs, and the answer when it does not work.
struct Program {
    command: Value,
    seconds: Value,
    has_shell: Value,
    env: Value,
    too_late: (Value, Value),
    fails: Value,
}

impl Program {
    /// Runs it to its end in the folder of the gateway. The result is a `CompletedProcess`.
    async fn run<'a>(&self, any: &Live<'a>) -> Step<Live<'a>> {
        let mut named = options(any, &self.seconds).await?;
        named["cwd"] = new("os:getcwd", (), json!({}));
        named["shell"] = self.has_shell.clone();
        named["env"] = self.env.clone();
        any.other("subprocess:run")
            .part_of_named("", [&self.command], named)
            .await
    }

    /// The answer for the program that ran too long, or for another error. A cancel goes on.
    fn refusal(&self, id: &Value, error: HermesError) -> Step<Value> {
        if error.is_cancel() {
            return Err(error);
        }
        let (code, text) = if error.is("subprocess:TimeoutExpired") {
            self.too_late.clone()
        } else {
            (self.fails.clone(), error.to_string().into())
        };
        Ok(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}}))
    }
}

/// How a request runs a program: it keeps the output as text, gives no input, and opens no window on Windows.
async fn options(any: &Live<'_>, seconds: &Value) -> Step<Value> {
    let no_window = "hermes_cli._subprocess_compat:windows_hide_flags";
    let no_window: i64 = any.function(no_window, ()).await?;
    Ok(json!({
        "capture_output": true, "text": true, "encoding": "utf-8", "errors": "replace", "timeout": seconds,
        "stdin": any.other("subprocess:DEVNULL"), "creationflags": no_window,
    }))
}

/// What a program wrote, its output before its errors.
async fn written(done: &Live<'_>) -> Step<String> {
    let Tuple { items }: Tuple<(Option<String>, Option<String>)> =
        read(done, &["stdout", "stderr"]).await?;
    let both = [items.0, items.1].into_iter().flatten();
    let both: Vec<_> = both.filter(|text| !text.is_empty()).collect();
    Ok(strip(&both.join("\n")).to_owned())
}

/// Runs a command of `hermes` that asks nothing, and gives its output.
async fn run_hermes(request: &Request<'_>) -> Step<Value> {
    const MOST_SECONDS: i64 = 600;
    const MOST_LETTERS: usize = 48_000;

    let argv = request.params.get("argv").cloned().unwrap_or(json!([]));
    let words = argv.as_array();
    let Some(words) = words.filter(|words| words.iter().all(Value::is_string)) else {
        return Ok(request.no(4003, "argv must be list[str]"));
    };
    let hint: Value = request
        .server("_cli_exec_blocked")
        .call("", [words])
        .await?;
    if is_true(&hint) {
        let blocked = json!({"blocked": true, "hint": hint, "code": -1, "output": ""});
        return Ok(request.ok(blocked));
    }
    let seconds = request.params.get("timeout").map_or(Ok(240), whole)?;
    // The program needs the logins. The usual list of variables has no path of Python, so it is put back.
    let env = request.server("hermes_subprocess_env");
    let env = env
        .part_of_named("", (), json!({"inherit_credentials": true}))
        .await?;
    let env = request
        .any
        .made_by(
            "hermes_cli._subprocess_compat:restore_ambient_pythonpath",
            [env],
        )
        .await?;
    let mut command = vec![
        json!(request.any.other("sys:executable")),
        "-P".into(),
        "-m".into(),
        "hermes_cli.main".into(),
    ];
    command.extend(words.iter().cloned());
    let program = Program {
        command: command.into(),
        seconds: seconds.min(MOST_SECONDS).into(),
        has_shell: false.into(),
        env: json!(env),
        too_late: (5016.into(), "cli.exec: timeout".into()),
        fails: 5017.into(),
    };
    let work = async {
        let done = program.run(&request.any).await?;
        let code: Value = done.field("returncode").await?;
        let mut output = written(&done).await?;
        if output.is_empty() {
            "(no output)".clone_into(&mut output);
        }
        let output = first_letters(&output, MOST_LETTERS);
        Ok(request.ok(json!({"blocked": false, "code": code, "output": output})))
    };
    match work.await {
        Ok(answer) => Ok(answer),
        Err(error) => program.refusal(&request.id, error),
    }
}

/// The full name of a command. A client can have only its short name.
async fn find_command(request: &Request<'_>) -> Step<Value> {
    let name = request.given("name").unwrap_or_else(|| "".into());
    let find = request.any.other("hermes_cli.commands:resolve_command");
    let Some(command) = find.make("", [name]).await? else {
        let name = str_of(request.get("name"));
        return Ok(request.no(4011, format!("unknown command: {name}")));
    };
    let Tuple { items }: Tuple<(Value, Value)> = read(&command, &["name", "category"]).await?;
    let (name, category) = items;
    let words: Value = command.call("describe", ()).await?;
    Ok(request.ok(json!({"canonical": name, "description": words, "category": category})))
}

/// The settings that `/config` shows. Only the last four letters of the key leave this function.
async fn settings(request: &Request<'_>) -> Step<Value> {
    let config = request.server("_load_cfg").part_of("", ()).await?;
    let value = async |name: &str, other: Value| {
        let value: Plain = config.call("get", (name, other)).await?;
        Step::Ok(value.0)
    };
    // A profile can have its own login in the environment.
    let login = async |variable: &str, name: &str| {
        let read = request.any.other("agent.secret_scope:get_secret");
        let own: Value = read.call("", (variable, "")).await?;
        if is_true(&own) {
            Ok(own)
        } else {
            value(name, "".into()).await
        }
    };
    let key = login("HERMES_API_KEY", "api_key").await?;
    let key = key.as_str().ok_or_else(|| {
        let text = format!("object of type '{}' has no len()", class_name(&key));
        HermesError::new("builtins:TypeError", text)
    })?;
    let hidden = match key.char_indices().rev().nth(3) {
        Some((start, _)) if start > 0 => format!("****{}", &key[start..]),
        _ => "(not set)".to_owned(),
    };
    let address = login("HERMES_BASE_URL", "base_url").await?;
    let address = Some(address).filter(is_true);
    let address = address.unwrap_or_else(|| "(default)".into());
    let model: Value = request.server("_resolve_model").call("", ()).await?;
    let turns: Value = request.server("_cfg_max_turns").call("", [&config]).await?;
    let label = "hermes_cli.config_turn_limit:turn_limit_label";
    let turns: Value = request.any.function(label, [turns]).await?;
    let sets = joined(&value("enabled_toolsets", json!([])).await?)?;
    let sets = if sets.is_empty() { "all" } else { &sets };
    let is_verbose = to_text(&value("verbose", false.into()).await?);
    let folder: Value = request.any.function("os:getcwd", ()).await?;
    let file = request
        .server("_active_config_path")
        .part_of("", ())
        .await?;
    let file: Value = file.function("builtins:str", [&file]).await?;
    Ok(request.ok(json!({"sections": [
        {"title": "Model", "rows": [["Model", model], ["Base URL", Plain(address)], ["API Key", hidden]]},
        {"title": "Agent", "rows": [["Max Turns", turns], ["Toolsets", sets], ["Verbose", is_verbose]]},
        {"title": "Environment", "rows": [["Working Dir", folder], ["Config File", file]]},
    ]})))
}

/// `", ".join(value)`. A person can write one word in the place of a list.
fn joined(value: &Value) -> Step<String> {
    let wrong = |text: String| HermesError::new("builtins:TypeError", text);
    if let Some(text) = value.as_str() {
        let letters: Vec<_> = text.chars().map(String::from).collect();
        return Ok(letters.join(", "));
    }
    let Some(items) = value.as_array() else {
        return Err(wrong("can only join an iterable".to_owned()));
    };
    let words = items.iter().enumerate().map(|(place, item)| {
        item.as_str().ok_or_else(|| {
            let class = class_name(item);
            wrong(format!(
                "sequence item {place}: expected str instance, {class} found"
            ))
        })
    });
    Ok(words.collect::<Step<Vec<_>>>()?.join(", "))
}

/// The home and the folder of a chat for the time of one work. The skills and the quick commands of a person depend on
/// both. Without a chat, they are those of the profile and of the folder that the request names.
async fn in_home(call: &Call, folder: Value, profile: &Value) -> Step<()> {
    let homes = Live::name(call, "hermes_constants:set_hermes_home_override");
    let chat = match Live::optional(call, "session") {
        Some(chat) if chat.is_true().await? => Some(chat),
        _ => None,
    };
    let mut home = match &chat {
        Some(chat) => chat.call("get", ["profile_home"]).await?,
        None => Value::Null,
    };
    if chat.is_none() && is_true(profile) {
        let find = homes.other("tui_gateway.server:_profile_home");
        home = match find.make("", [profile]).await? {
            Some(home) => home.function("builtins:str", [&home]).await?,
            None => Value::Null,
        };
    }
    let mut folder = folder;
    if !is_true(&folder) {
        folder = match &chat {
            Some(chat) => chat.call("get", ["cwd"]).await?,
            None => Value::Null,
        };
    }
    let old_home = if is_true(&home) {
        Some(homes.part_of("", [home]).await?)
    } else {
        None
    };
    let folders = homes.other("agent.runtime_cwd:set_session_cwd");
    let old_folder = if is_true(&folder) {
        Some(folders.part_of("", [to_text(&folder)]).await?)
    } else {
        None
    };
    let done = call.give::<IgnoredAny>(Value::Null).await;
    if let Some(old) = old_folder {
        let end = homes.other("agent.runtime_cwd:reset_session_cwd");
        end.call::<IgnoredAny>("", [old]).await?;
    }
    if let Some(old) = old_home {
        let end = homes.other("hermes_constants:reset_hermes_home_override");
        end.call::<IgnoredAny>("", [old]).await?;
    }
    done.map(drop)
}
