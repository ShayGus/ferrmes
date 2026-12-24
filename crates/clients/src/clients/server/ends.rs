//! The store of a profile for one request, a picture of the clipboard, and what the program does when the system ends
//! it.

use serde_json::{Value, json};

use super::own;
use crate::{
    access::ask::things,
    busy::{NONE, made},
    clients::module,
    commands::{
        server::Request,
        step::{Step, except},
    },
    python::{is_true, str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner, plain},
        values::Object,
    },
    turn::tools::{give_this, given, inside, quiet, tell},
};

macro_rules! entry {
    ($name:literal) => {
        concat!("tui_gateway.entry:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.server:_profile_db",
        |call, params: Value, writer: bool| async { profile_store(call, &params, writer).await }
    ),
    flow!("tui_gateway.server:register_method", |call| async {
        Live::name(call, "tui_gateway.server:_methods")
            .put("", given("name"), given("fn"))
            .await
    }),
    flow!("tui_gateway.server:method", |call| async {
        let any = Live::name(call, "tui_gateway.server:_methods");
        any.callback(
            "tui_gateway.server:method.<locals>.dec",
            json!({"name": given("name")}),
            &["fn"],
        )
        .await
    }),
    inner!("tui_gateway.server:method.<locals>.dec", |call| async {
        let any = Live::name(call, "tui_gateway.server:register_method");
        any.call::<()>("", (given("name"), given("fn"))).await?;
        Ok::<_, HermesError>(given("fn"))
    }),
    flow!(
        "tui_gateway.methods_prompt:_.clipboard.paste",
        |call| async { paste(&Request::of(call).ok_or_else(for_python)?).await }
    ),
    flow!(
        "tui_gateway.server_requests:reset_for_tests",
        |call| async {
            let lock = Live::name(call, "tui_gateway.server_requests:_lock");
            let clear = async {
                for table in ["_open", "_answering_clients"] {
                    let table = lock.other(&format!("tui_gateway.server_requests:{table}"));
                    tell(&table, "clear", ()).await?;
                }
                Ok(())
            };
            lock.hold("", clear).await
        }
    ),
    // The two methods of a connection. Each kind of connection has its own ones.
    plain!("tui_gateway.transport:Transport.write", &[], || Value::Null),
    plain!("tui_gateway.transport:Transport.close", &[], || Value::Null),
    flow!(entry!("_shutdown_grace_seconds"), |call| async {
        let standard = Live::name(call, entry!("_DEFAULT_SHUTDOWN_GRACE_S"));
        let standard: f64 = standard.field("").await?;
        let name = "HERMES_TUI_GATEWAY_SHUTDOWN_GRACE_S";
        let limit: f64 = Live::name(call, entry!("env_float"))
            .call("", (name, standard))
            .await?;
        Ok::<_, HermesError>(if limit > 0.0 { limit } else { standard })
    }),
    flow!(entry!("_append_crash_log"), |call, header: String| async {
        quiet(append(call, &header).await).map(drop)
    }),
    flow!(entry!("_hard_exit"), |call| async {
        let any = Live::name(call, "os:_exit");
        let mark = "hermes_cli.observability.shared_metrics_process:stamp_exit";
        quiet(any.function::<Value>(mark, ["clean"]).await)?;
        // A program that does not listen to the friendly signal still runs. It must not live longer than its parent.
        let kill =
            any.other("terminal_backends.environment_foreground:kill_live_foreground_processes");
        quiet(kill.call_named::<Value>("", (), json!({"now": true})).await)?;
        any.call::<()>("", [0]).await
    }),
    flow!(entry!("_log_signal"), |call, signum: i64| async {
        on_signal(call, signum).await
    }),
    inner!(entry!("_log_signal.<locals>._dump"), |call| async {
        stacks(call).await
    }),
    flow!(entry!("_install_signal"), |call| async {
        let any = Live::name(call, "signal:signal");
        let signal = made(
            "builtins:getattr",
            &(module(&any, "signal").await?, given("signame"), Value::Null),
        );
        install(&any, signal).await
    }),
];

/// Only the first thread can set the function of a signal. Windows does not have all signals.
async fn install(any: &Live<'_>, signal: Value) -> Step<()> {
    let known: Value = any
        .function(
            "builtins:isinstance",
            (&signal, Object::name("signal:Signals")),
        )
        .await?;
    let here = made("threading:current_thread", &NONE);
    let main = made("threading:main_thread", &NONE);
    if !is_true(&known) || !any.function::<bool>("operator:is_", (here, main)).await? {
        return Ok(());
    }
    match any.call::<Value>("", (signal, given("handler"))).await {
        Err(error) if !is_refused(&error) => Err(error),
        _ => Ok(()),
    }
}

fn is_refused(error: &HermesError) -> bool {
    [
        "builtins:ValueError",
        "builtins:OSError",
        "builtins:RuntimeError",
    ]
    .contains(&error.class())
}

/// The store of the profile that a request names. The store of this gateway stays open for all. Another profile gets
/// its own connection for this request, which can only read, because its own gateway writes there.
async fn profile_store(call: &Call, params: &Value, writer: bool) -> Step<()> {
    let any = Live::name(call, "tui_gateway.server:_methods");
    let profile = params
        .get("profile")
        .filter(|name| is_true(name))
        .map(str_of);
    let profile = profile
        .map(|name| strip(&name).to_owned())
        .filter(|name| !name.is_empty());
    let Some(home) = own(&any, "_profile_home").make("", [&profile]).await? else {
        let store = own(&any, "_get_db").make("", ()).await?;
        return give_this(call, store).await;
    };
    let home = json!({"home": made("pathlib:Path", &[home])});
    let open = async {
        let scope = any
            .other("persistence_assembly:profile_scope")
            .part_of_named("", (), home)
            .await?;
        if writer {
            let open = any.other("persistence_assembly:open_persistence");
            return open.make_named("", [scope], json!({"eager": true})).await;
        }
        let place = any
            .other("persistence_assembly:store_location")
            .make("", [&scope])
            .await?;
        let Some(place) = place else {
            let text = "Browsing a profile's sessions needs a file-backed session store; this profile's store has \
                        no file.";
            return Err(HermesError::new("builtins:RuntimeError", text));
        };
        let prepare = own(&any, "_bootstrap_served_profile_store");
        prepare
            .call::<Value>("", [inside(&scope, "profile_dir")])
            .await?;
        let open = any.other("hermes_cli.web_server_sessions:_open_session_db_at_path");
        open.make_named("", [place], json!({"read_only": true}))
            .await
    };
    let store = match except(open.await)? {
        Ok(store) => store,
        Err(error) => {
            let name = profile.as_deref().unwrap_or("None");
            tracing::warn!(
                "TUI profile session store unavailable for {name}: {}",
                error.text()
            );
            None
        }
    };
    let done = give_this(call, &store).await;
    if let Some(store) = store {
        quiet(store.call::<Value>("close", ()).await)?;
    }
    done
}

/// Adds the picture of the clipboard to the next message.
async fn paste(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let found = request
        .server("_sess_building")
        .part_of("", (any, &request.id))
        .await?;
    let refused: Value = found.value(1).await?;
    if is_true(&refused) {
        return Ok(refused);
    }
    let chat = found.item(0).await?.ok_or_else(for_python)?;
    let save = match except(
        any.other("hermes_cli.clipboard:save_clipboard_image")
            .is_true()
            .await,
    )? {
        Ok(_) => any.other("hermes_cli.clipboard:save_clipboard_image"),
        Err(error) => {
            return Ok(request.no(5027, format!("clipboard unavailable: {}", error.text())));
        }
    };
    let count = chat.call::<i64>("get", ("image_counter", 0)).await? + 1;
    chat.put("", "image_counter", count).await?;
    let folder = request
        .server("_session_images_dir")
        .part_of("", [&chat])
        .await?;
    folder
        .call_named::<()>("mkdir", (), json!({"parents": true, "exist_ok": true}))
        .await?;
    let now = request.server("datetime").part_of("now", ()).await?;
    let now: String = now.call("strftime", ["%Y%m%d_%H%M%S"]).await?;
    let path = folder
        .part_of("joinpath", [format!("clip_{now}_{count}.png")])
        .await?;
    if !save.part_of("", [&path]).await?.is_true().await? {
        let count: i64 = chat.call("__getitem__", ["image_counter"]).await?;
        chat.put("", "image_counter", (count - 1).max(0)).await?;
        let has = any.other("hermes_cli.clipboard:has_clipboard_image");
        let text = if has.part_of("", ()).await?.is_true().await? {
            "Clipboard has image but extraction failed"
        } else {
            "No image found in clipboard"
        };
        return Ok(request.ok(json!({"attached": false, "message": text})));
    }
    let empty: [Value; 0] = [];
    let pictures = chat
        .part_of("setdefault", ("attached_images", empty))
        .await?;
    tell(&pictures, "append", [made("builtins:str", &[&path])]).await?;
    let answer = request
        .server("_attached_image_result")
        .part_of("", (&chat, &path))
        .await?;
    Ok(request.ok(answer))
}

/// Adds an entry to the file with the crashes. `dump` writes the details.
async fn append(call: &Call, header: &str) -> Step<()> {
    let path = Live::name(call, entry!("_CRASH_LOG"));
    let folder = made("os.path:dirname", &[&path]);
    let make = path.other("os:makedirs");
    make.call_named::<()>("", [folder], json!({"exist_ok": true}))
        .await?;
    let open = path
        .other("builtins:open")
        .open("", (&path, "a"), json!({"encoding": "utf-8"}))
        .await?;
    let file = open.object()?;
    let write = async {
        file.call::<Value>("write", [format!("\n=== {header} ===\n")])
            .await?;
        if let Some(dump) = Live::optional(call, "dump") {
            dump.call::<Value>("", [&file]).await?;
        }
        Ok(())
    };
    let done = write.await;
    open.leave(done).await
}

/// The system ends the program. Writes which signal it was and what each thread did, saves the chats, and ends. A thread
/// that hangs has a short time, and then the program ends anyway.
async fn on_signal(call: &Call, number: i64) -> Step<()> {
    let any = Live::name(call, entry!("_append_crash_log"));
    let signals = module(&any, "signal").await?;
    let names = ["SIGPIPE", "SIGTERM", "SIGHUP", "SIGINT", "SIGBREAK"];
    let mut name = format!("signal {number}");
    for known in names {
        let value = made("builtins:getattr", &(&signals, known, -1)); // Windows does not have all of them
        if any.function::<i64>("builtins:int", [value]).await? == number {
            known.clone_into(&mut name);
        }
    }
    let now: String = any.function("time:strftime", ["%Y-%m-%d %H:%M:%S"]).await?;
    let known = json!({"frame": given("frame")});
    let dump = any
        .callback(entry!("_log_signal.<locals>._dump"), known, &["f"])
        .await?;
    any.call::<()>("", (format!("{name} received · {now}"), dump))
        .await?;
    let error = any.other("sys:stderr");
    let line = json!({"file": error, "flush": true});
    any.other("builtins:print")
        .call_named::<()>("", [format!("[gateway-signal] {name}")], line)
        .await?;
    let limit = made(entry!("_shutdown_grace_seconds"), &NONE);
    let timer = any
        .other("threading:Timer")
        .part_of("", (limit, Object::name(entry!("_hard_exit"))))
        .await?;
    timer.set("daemon", true).await?;
    tell(&timer, "start", ()).await?;
    quiet(
        any.function::<Value>("tui_gateway.server:_shutdown_sessions", ())
            .await,
    )?;
    any.function::<()>("sys:exit", [0]).await
}

/// What each thread does now, for the file with the crashes.
async fn stacks(call: &Call) -> Step<()> {
    let file = Live::argument(call, "f");
    let write = async |text: String| file.call::<Value>("write", [text]).await.map(drop);
    if let Some(frame) = Live::optional(call, "frame") {
        write("main-thread stack at signal delivery:\n".to_owned()).await?;
        let print = file.other("traceback:print_stack");
        print
            .call_named::<()>("", [frame], json!({"file": &file}))
            .await?;
    }
    let threads = made("operator:call", &[Object::name("threading:_active.values")]);
    for thread in things(&file, threads).await? {
        let id: Value = thread.field("ident").await?;
        let name = str_of(&thread.field("name").await?);
        write(format!("\n--- thread {name} (id={}) ---\n", str_of(&id))).await?;
        let frames = file.other("sys:_current_frames").part_of("", ()).await?;
        let frame = frames.make("get", [id]).await?;
        let lines: Vec<String> = file.function("traceback:format_stack", [frame]).await?;
        write(lines.concat()).await?;
    }
    Ok(())
}
