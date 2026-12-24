//! Small helpers of the older server: numbers of the environment, the sheet of a pet, the text for a chat that works,
//! pictures in a message, and the store of a profile.

use serde_json::{Value, json};

use super::{
    super::{
        loose::{dict, split_lines, text, to_text},
        quoting::quote,
        step::{Step, bound_with, each, except, is_a, new},
    },
    todo::end_of,
};
use crate::{
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::inner,
        values::{HermesPath, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway._env:_env_number", |call| {
        let kind = Live::argument(&call, "cast");
        setting(&kind, call.get("name")?, call.get("default")?).await
    }),
    function!("tui_gateway._env:env_float", |call| {
        let kind = Live::name(&call, "builtins:float");
        setting(&kind, call.get("name")?, call.get("default")?).await
    }),
    function!("tui_gateway._env:env_int", |call| {
        let kind = Live::name(&call, "builtins:int");
        setting(&kind, call.get("name")?, call.get("default")?).await
    }),
    Rule::plain("tui_gateway.pet_sheet:_pet_sheet_revision", &[], |call| {
        let sheet: HermesPath = call.get("spritesheet")?;
        Some(version(&sheet).into())
    }),
    function!("tui_gateway.pet_sheet:_clone_pet_payload", |call| {
        copy(&Live::argument(&call, "payload")).await
    }),
    function!("tui_gateway.pet_sheet:_pet_row_frame_counts", |call| {
        let sheet = Live::argument(&call, "spritesheet");
        except(moves(&sheet).await).map(|moves| moves.unwrap_or_else(|_| json!({})))
    }),
    function!("tui_gateway.pet_sheet:_pet_state_rows", |call| {
        moods(&Live::argument(&call, "spritesheet")).await
    }),
    Rule::plain("tui_gateway.user_messages:_identity", &[], |call| {
        let company: Value = call.get("surface")?;
        let company = dict(&company).and_then(|surface| surface.get("provider"));
        let company = company.map_or_default(text);
        Some(match strip(&company) {
            "" => "".into(),
            company => format!(" ({company})").into(),
        })
    }),
    Rule::plain("tui_gateway.user_messages:busy_message", &[], |call| {
        let command: String = call.get("command")?;
        Some(busy(&command, call.get("compressing")?).into())
    }),
    function!("tui_gateway.side_attachments:side_run_message", |call| {
        let agent = Live::argument(&call, "agent");
        let paths: Vec<Value> = call.get("paths")?;
        let words: Value = call.get("text")?;
        if paths.is_empty() {
            return Some(words.into());
        }
        let send = agent.other("tui_gateway.server:_route_turn_images");
        let message = send.make("", (&agent, words, paths)).await;
        message.map(|message| json!(message))
    }),
    function!("tui_gateway.session_history:_bridged_tool_labels", |call| {
        let args = Live::argument(&call, "args");
        labels(&args, call.get("name")?).await
    }),
    function!(
        "tui_gateway.session_history:_active_image_routing_identity",
        |call| {
            let agent = Live::argument(&call, "agent");
            model_of(&agent).await.map(|items| json!(Tuple { items }))
        }
    ),
    function!(
        "tui_gateway.session_history:_build_image_ref_message",
        |call| {
            let any = Live::argument(&call, "image_paths");
            let words: Option<String> = call.get("user_text")?;
            let paths: Vec<Value> = call.get("image_paths")?;
            with_pictures(&any, words.unwrap_or_default(), &paths).await
        }
    ),
    function!("tui_gateway.store_handles:_is_handle", |call| {
        match Live::optional(&call, "db") {
            Some(store) => store.is_one_of(&["persistence_assembly:Persistence"]).await,
            None => Ok(false),
        }
    }),
    function!(
        "tui_gateway.store_handles:_bootstrap_served_profile_store",
        |call| { make_store(&Live::argument(&call, "profile_home")).await }
    ),
    function!("tui_gateway.checkpoints:_resolve_checkpoint_hash", |call| {
        let store = Live::argument(&call, "mgr");
        let (folder, name): (Value, Value) = (call.get("cwd")?, call.get("ref")?);
        saved_state(&store, &folder, &name).await
    }),
    function!("tui_gateway.render:_rich", |call| {
        let any = Live::argument(&call, "args");
        let args: Tuple<Vec<Value>> = call.get("args")?;
        rich(&any, call.get("name")?, &args.items, &call.get("cols")?).await
    }),
    function!("tui_gateway.render:render_diff", |call| {
        let any = Live::argument(&call, "text");
        let args = [call.get::<Value>("text")?];
        rich(&any, "render_diff".to_owned(), &args, &call.get("cols")?).await
    }),
    function!(
        "tui_gateway.tool_progress:_redact_tui_verbose_text",
        |call| {
            let words = Live::argument(&call, "text");
            without_secrets(&words).await
        }
    ),
    function!("tui_gateway.tool_progress:_verbose_text", |call| {
        let (first, second) = (
            Live::argument(&call, "render"),
            Live::argument(&call, "fallback"),
        );
        let words = async {
            let words = match except(first.part_of("", ()).await)? {
                Ok(words) => words,
                Err(_) => second.part_of("", ()).await?,
            };
            without_secrets(&words).await
        };
        words.await
    }),
    inner!("gateway.session_command_sink:capture", |call| async {
        let sink = Live::name(call, "gateway.session_command_sink:CommandSink");
        let sink = sink.part_of("", ()).await?;
        bound_with(call, "gateway.session_command_sink:_SINK", &sink, &sink).await
    }),
    function!("gateway.session_command_sink:active_sink", |call| {
        let now = Live::name(&call, "gateway.session_command_sink:_SINK");
        now.make("get", ()).await.map(|sink| json!(sink))
    }),
    function!(
        "tui_gateway.change_notice_log:ChangeNoticeLog.__init__",
        |call| { begin(&Live::argument(&call, "self")).await }
    ),
    function!(
        "tui_gateway.change_notice_log:ChangeNoticeLog.reset",
        |call| {
            let log = Live::argument(&call, "self");
            let clear = async {
                log.call::<Value>("_sessions_seq.clear", ()).await?;
                log.call::<Value>("_projects_seq.clear", ()).await
            };
            log.hold("_lock", clear).await
        }
    ),
    function!(
        "tui_gateway.methods_complete:_backend_dir_entries",
        |call| {
            let any = Live::name(&call, "tools.terminal_tool:terminal_tool");
            let folder: String = call.get("search_dir")?;
            folder_there(&any, &folder, call.get("session_key")?).await
        }
    ),
    function!("tui_gateway.loop_noise:_is_benign_teardown", |call| {
        is_noise(&Live::argument(&call, "context")).await
    }),
    function!("tui_gateway.loop_noise:install_loop_noise_filter", |call| {
        hide_noise(&Live::argument(&call, "loop")).await
    }),
    function!(ON_ERROR, |call| {
        let (running, error) = (
            Live::argument(&call, "loop"),
            Live::argument(&call, "context"),
        );
        tell_error(&running, &error, Live::optional(&call, "previous")).await
    }),
];

const ON_ERROR: &str = "tui_gateway.loop_noise:install_loop_noise_filter.<locals>._handler";

/// Whether the event loop only complains that a client was gone when its connection closed.
async fn is_noise(context: &Live<'_>) -> Step<bool> {
    let Some(error) = context.make("get", ["exception"]).await? else {
        return Ok(false);
    };
    let lost = [
        "builtins:ConnectionResetError",
        "builtins:ConnectionAbortedError",
        "builtins:BrokenPipeError",
    ];
    if !error.is_one_of(&lost).await? {
        return Ok(false);
    }
    for name in ["callback", "handle"] {
        let thing = context.later("get", [name]).await?;
        let text: String = context.function("builtins:repr", [thing]).await?;
        if text.contains("_call_connection_lost") {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Keeps the noise about lost clients out of the log. All other errors go where they went before.
async fn hide_noise(running: &Live<'_>) -> Step<Value> {
    let mark = "_hermes_noise_filter_installed";
    let has_mark: Option<Value> = running.known_field(mark).await?;
    if has_mark.is_some_and(|has_mark| is_true(&has_mark)) {
        return Ok(Value::Null);
    }
    let previous = running.make("get_exception_handler", ()).await?;
    let names = ["loop", "context"];
    let known = json!({"previous": previous});
    let tell = running.callback(ON_ERROR, known, &names).await?;
    running
        .call::<Value>("set_exception_handler", [tell])
        .await?;
    // A loop of another kind can refuse a new field.
    if let Err(error) = running.set(mark, true).await {
        let known = ["builtins:AttributeError", "builtins:TypeError"];
        if !is_a(running, &error, &known).await? {
            return Err(error);
        }
    }
    Ok(Value::Null)
}

async fn tell_error(
    running: &Live<'_>,
    context: &Live<'_>,
    previous: Option<Live<'_>>,
) -> Step<Value> {
    let is_noise = "tui_gateway.loop_noise:_is_benign_teardown";
    if running.function(is_noise, [context]).await? {
        let error: Value = context.call("get", ["exception"]).await?;
        let error = to_text(&error);
        tracing::debug!("ws peer hangup during teardown (suppressed): {error}");
        return Ok(Value::Null);
    }
    match previous {
        Some(previous) => previous.call::<Value>("", (running, context)).await?,
        None => running.call("default_exception_handler", [context]).await?,
    };
    Ok(Value::Null)
}

/// A number of the environment. A wrong text gives the number for no text.
async fn setting(kind: &Live<'_>, name: String, without: Value) -> Step<Value> {
    let words: Option<String> = kind.function("os:environ.get", [name]).await?;
    let words = words.filter(|words| !words.is_empty());
    let words = words.map_or_else(|| without.clone(), Value::from);
    match kind.call("", [words]).await {
        Err(error) => {
            let classes = ["builtins:TypeError", "builtins:ValueError"];
            if is_a(kind, &error, &classes).await? {
                Ok(without)
            } else {
                Err(error)
            }
        }
        number => number,
    }
}

/// The time and the size of the picture. A client loads the picture again when they change.
fn version(sheet: &HermesPath) -> String {
    use std::os::unix::fs::MetadataExt;
    let Ok(about) = sheet.path.metadata() else {
        return "0:0".to_owned();
    };
    let time = i128::from(about.mtime()) * 1_000_000_000 + i128::from(about.mtime_nsec());
    format!("{time}:{}", about.size())
}

/// A copy that a client can change. The pictures stay in Python, because they are large.
async fn copy(pet: &Live<'_>) -> Step<Value> {
    let copy = pet.other("builtins:dict").part_of("", [pet]).await?;
    for (name, class) in [
        ("framesByState", "builtins:dict"),
        ("framesByRow", "builtins:dict"),
        ("stateRows", "builtins:list"),
    ] {
        if let Some(part) = pet.make("get", [name]).await?
            && part.is_one_of(&[class]).await?
        {
            copy.put("", name, new(class, [part], json!({}))).await?;
        }
    }
    Ok(json!(copy))
}

/// The names of the rows for a sheet with this many rows.
async fn rows(any: &Live<'_>, count: i64) -> Step<Vec<Value>> {
    let rows = new(
        "agent.pet.constants:state_rows_for_grid",
        [count],
        json!({}),
    );
    any.function("builtins:list", [rows]).await
}

/// How many pictures each row of the sheet has before the first empty one.
async fn moves(sheet: &Live<'_>) -> Step<Value> {
    let size = async |name: &str| {
        let size = sheet.other(&format!("agent.pet.constants:{name}"));
        size.field::<i64>("").await
    };
    let open = sheet.other("PIL.Image:open");
    let scope = open.open("", [sheet], json!({})).await?;
    let picture = scope.object()?.part_of("convert", ["RGBA"]).await;
    let picture = scope.leave(picture).await?;
    let (width, height) = (size("FRAME_W").await?, size("FRAME_H").await?);
    let columns = (picture.field::<i64>("width").await? / width).max(1);
    let lines = (picture.field::<i64>("height").await? / height).max(1);
    let names = rows(sheet, lines).await?;
    let mut boxes = Vec::new();
    for (top, _) in (0..lines).map(|line| line * height).zip(&names) {
        for left in (0..columns).map(|column| column * width) {
            let items = (left, top, left + width, top + height);
            boxes.push(Tuple { items });
        }
    }
    let cut = picture.part("crop").await?;
    let parts = new("builtins:map", (cut, boxes), json!({}));
    let is_empty = sheet.other("agent.pet.render:_frame_is_blank");
    let are_empty: Vec<bool> = each(&is_empty, parts).await?.field("").await?;
    let in_row = usize::try_from(columns).unwrap_or(1);
    let counts = are_empty.chunks(in_row).map(|row| {
        let first = row.iter().position(|is_empty| *is_empty);
        first.unwrap_or(in_row)
    });
    let counts = names.iter().map(to_text).zip(counts.map(Value::from));
    Ok(Value::Object(counts.collect()))
}

/// The names of the rows of this sheet. A sheet that nobody can read has the usual ones.
async fn moods(sheet: &Live<'_>) -> Step<Value> {
    let read = async {
        let open = sheet.other("PIL.Image:open");
        let scope = open.open("", [sheet], json!({})).await?;
        let height = async { scope.object()?.field::<i64>("height").await };
        let height = height.await;
        let height = scope.leave(height).await?;
        let one = sheet.other("agent.pet.constants:FRAME_H");
        let one: i64 = one.field("").await?;
        rows(sheet, (height / one).max(1)).await
    };
    if let Ok(rows) = except(read.await)? {
        return Ok(rows.into());
    }
    let rows = sheet.other("agent.pet.constants:STATE_ROWS");
    sheet.function("builtins:list", [rows]).await
}

/// Why a command cannot run now.
fn busy(command: &str, is_shorter: bool) -> String {
    let command = command.trim_start_matches('/');
    if is_shorter {
        format!("session busy — a /compress is running; run /{command} when it finishes.")
    } else {
        format!(
            "session busy — Hermes is still replying. Stop the current reply first (Stop button, or Ctrl+C in a \
             terminal), then run /{command}."
        )
    }
}

async fn labels(args: &Live<'_>, name: Value) -> Step<Value> {
    let make = args.other("agent.display:tool_labels_for_call");
    let labels = make.part_of("", (name, args)).await?;
    let shown = args.other("operator:methodcaller");
    let shown = shown.part_of("", ["as_payload"]).await?;
    each(&shown, labels).await?.field("").await
}

/// The company and the model that read the pictures of a message.
async fn model_of(agent: &Live<'_>) -> Step<(Value, Value)> {
    let get = async |name: &str, other: &str| {
        let own: Option<Value> = agent.known_field(name).await?;
        if let Some(own) = own.filter(is_true) {
            return Ok(own);
        }
        let other = format!("agent.auxiliary_client:{other}");
        agent.function::<Value>(&other, ()).await
    };
    Ok((
        get("provider", "_read_main_provider").await?,
        get("model", "_read_main_model").await?,
    ))
}

/// The message with the names of its pictures. The model looks at a picture with a tool.
async fn with_pictures(any: &Live<'_>, words: String, paths: &[Value]) -> Step<String> {
    let mut lines = Vec::new();
    for path in paths {
        let path: HermesPath = any.function("pathlib:Path", [path]).await?;
        if !path.path.exists() {
            continue;
        }
        let name = path.path.file_name().unwrap_or_default();
        lines.push(format!(
            "[The user attached an image: {}]\n[Examine it with the vision_analyze tool using image_url: {}]",
            name.to_string_lossy(),
            path.path.display()
        ));
    }
    let lines = lines.join("\n\n");
    Ok(match (lines.is_empty(), words.is_empty()) {
        (false, false) => format!("{lines}\n\n{words}"),
        (false, true) => lines,
        (true, false) => words,
        (true, true) => "What do you see in this image?".to_owned(),
    })
}

/// Makes the database of a profile that has none.
async fn make_store(home: &Live<'_>) -> Step<Value> {
    let of_store = |name: &str| home.other(&format!("persistence_assembly:{name}"));
    let path = new("pathlib:Path", [home], json!({}));
    let scope = of_store("profile_scope");
    let scope = scope.part_of_named("", (), json!({"home": path})).await?;
    let is_there = match of_store("store_location").make("", [&scope]).await? {
        Some(file) => {
            let size = async {
                file.part_of("stat", ())
                    .await?
                    .field::<i64>("st_size")
                    .await
            };
            match size.await {
                Ok(size) => size > 0,
                Err(error) if is_a(home, &error, &["builtins:FileNotFoundError"]).await? => false,
                Err(error) => return Err(error),
            }
        }
        None => is_true(&of_store("store_exists").call("", [&scope]).await?),
    };
    if is_there {
        return Ok(Value::Null);
    }
    let open = of_store("open_persistence");
    let store = open
        .part_of_named("", [&scope], json!({"eager": true}))
        .await?;
    store.call("close", ()).await
}

/// The number of a saved state of the files, from the name that a person typed.
async fn saved_state(store: &Live<'_>, folder: &Value, name: &Value) -> Step<Value> {
    let all = store.part_of("list_checkpoints", [folder]).await?;
    let find = "agent.checkpoints.refs:resolve_checkpoint_ref";
    store.function(find, (all, name)).await
}

/// Writes a text with colors for this width. `None` when Hermes has no such function or it fails.
async fn rich(any: &Live<'_>, name: String, args: &[Value], width: &Value) -> Step<Value> {
    let module = new("importlib:import_module", ["agent.rich_output"], json!({}));
    let write = any.other("builtins:getattr").make("", (module, name)).await;
    let write = match write {
        Ok(Some(write)) => write,
        Ok(None) => return Ok(Value::Null),
        Err(error) => {
            let classes = ["builtins:ImportError", "builtins:AttributeError"];
            return if is_a(any, &error, &classes).await? {
                Ok(Value::Null)
            } else {
                Err(error)
            };
        }
    };
    let shown = write.make_named("", args, json!({"cols": width})).await;
    match except(shown)? {
        Ok(shown) => Ok(json!(shown)),
        // An older one does not know the width.
        Err(error) if is_a(any, &error, &["builtins:TypeError"]).await? => {
            write.make("", args).await.map(|shown| json!(shown))
        }
        Err(_) => Ok(Value::Null),
    }
}

/// The end of a long text, without secrets. When this fails, the client gets nothing.
async fn without_secrets(words: &Live<'_>) -> Step<String> {
    let remove = words.other("agent.redact:redact_sensitive_text");
    let words = new("builtins:str", [words], json!({}));
    let words = remove.call_named::<String>("", [words], json!({"force": true}));
    Ok(except(words.await)?.map_or_default(|words| end_of(&words)))
}

async fn begin(log: &Live<'_>) -> Step<Value> {
    log.set("_lock", new("threading:Lock", (), json!({})))
        .await?;
    log.set("_sessions_seq", json!({})).await?;
    log.set("_projects_seq", json!({})).await?;
    Ok(Value::Null)
}

/// The names in a folder of the computer where the commands of this chat run, and which of them are folders.
async fn folder_there(any: &Live<'_>, folder: &str, chat: Value) -> Step<Value> {
    const LOOK: &str = concat!(
        r#"d=$1; case $d in "~") d=$HOME;; "~/"*) d=$HOME${d#?};; esac; [ -d "$d" ] || exit 0; "#,
        r#"for p in "$d"/* "$d"/.[!.]* "$d"/..?*; do [ -e "$p" ] || [ -L "$p" ] || continue; "#,
        r#"if [ -d "$p" ]; then printf "%s/\n" "${p##*/}"; else printf "%s\n" "${p##*/}"; fi; done"#,
    );
    let line = format!("sh -c {} sh {}", quote(LOOK), quote(folder));
    // The numbers for the makers of Hermes do not count this as work of the person.
    let uncounted =
        any.other("hermes_cli.observability.shared_metrics_loop:unmetered_backend_calls");
    let limits = json!({"task_id": chat, "timeout": 3, "force": true});
    let run = uncounted.within("", (), any.call_named::<String>("", [line], limits));
    let answer = except(run.await)?.and_then(|answer| {
        serde_json::from_str::<Value>(&answer)
            .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))
    });
    let Ok(answer) = answer else {
        return Ok(json!([]));
    };
    let end = &answer["exit_code"];
    if is_true(&answer["error"]) || !(end.is_null() || *end == 0) {
        return Ok(json!([]));
    }
    let names = text(&answer["output"]);
    let mut names: Vec<_> = split_lines(&names)
        .into_iter()
        .map(|line| (line.trim_end_matches('/').to_owned(), line.ends_with('/')))
        .filter(|(name, _)| !name.is_empty() && !name.contains('/'))
        .collect();
    names.sort();
    let names = names.into_iter().map(|items| Tuple { items });
    Ok(json!(names.collect::<Vec<_>>()))
}
