//! What each thread of a gateway did when a guard ends it, see `watchdog.rs`. It goes into a file and into the output for
//! errors, because the disk can be the reason why the gateway hangs. It is a part of `gateway/shutdown_watchdog.py` of
//! Hermes.

use std::fmt::{self, Write as _};

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{objects::pairs, watchdog::own};
use crate::{
    access::settings::as_float,
    commands::step::{Step, except, is_a, new},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple},
    },
};

/// The file, the line and the function of one step. Never a value, because it can be a secret or a message.
type Place = Tuple<(String, Value, String)>;

pub(super) const RULES: &[Rule] = &[
    flow!("gateway.shutdown_watchdog:_thread_name", |call| async {
        let ident = Live::argument(call, "ident");
        let all = own(&ident, "threading.enumerate");
        for thread in all.part_of("", ()).await?.items().await? {
            if thread
                .function("operator:eq", (thread.part("ident").await?, &ident))
                .await?
            {
                return thread.child("name").await;
            }
        }
        Ok(None)
    }),
    flow!(
        "gateway.shutdown_watchdog:_format_frame_stack",
        |call| async { stack(&Live::argument(call, "frame")).await }
    ),
    flow!(
        "gateway.shutdown_watchdog:_format_thread_stacks",
        |call| async {
            let near = Live::name(call, "builtins:str");
            match except(all_stacks(&near).await)? {
                Ok(text) => Ok(text),
                Err(error) => Ok(format!(
                    "(thread stacks unavailable: {})\n",
                    error.class_name()
                )),
            }
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_format_loop_thread_section",
        |call| async {
            let ident = Live::argument(call, "loop_thread_id");
            let stack = async {
                let frames = own(&ident, "sys._current_frames").part_of("", ()).await?;
                match frames.make("get", [&ident]).await? {
                    Some(frame) => {
                        let stack = own(&ident, "_format_frame_stack");
                        stack.call::<String>("", [frame]).await
                    }
                    None => Ok(
                        "(monitored loop thread stack unavailable: thread may have exited)\n"
                            .to_owned(),
                    ),
                }
            };
            let stack = match except(stack.await)? {
                Ok(stack) => stack,
                Err(error) => {
                    let class = error.class_name();
                    format!("(monitored loop thread stack unavailable: {class})\n")
                }
            };
            Ok::<_, HermesError>(format!(
                "--- monitored gateway loop thread stack ---\n{stack}"
            ))
        }
    ),
    flow!(
        "gateway.shutdown_watchdog:_write_watchdog_dump",
        |call, delay_s: Value, event: String| async {
            let path = Live::argument(call, "dump_path");
            write(&path, &delay_s, &event).await
        }
    ),
];

/// The last steps of a thread. The step where it is now comes last.
async fn stack(frame: &Live<'_>) -> Step<String> {
    if frame.child("").await?.is_none() {
        return Ok(String::new());
    }
    // One question for the whole thread, because the time is short.
    let frames = new("traceback:walk_stack", [frame], json!({}));
    let frames = new(
        "itertools:islice",
        (frames, own(frame, "_STDERR_STACK_FRAMES")),
        json!({}),
    );
    let first = new("operator:itemgetter", [0], json!({}));
    let frames = new("builtins:map", (first, frames), json!({}));
    let names = ["f_code.co_filename", "f_lineno", "f_code.co_name"];
    let place = new("operator:attrgetter", names, json!({}));
    let places = new("builtins:map", (place, frames), json!({}));
    let places: Vec<Place> = frame.function("builtins:list", [places]).await?;
    let mut text = String::new();
    for Tuple {
        items: (file, line, function),
    } in places.into_iter().rev()
    {
        writeln!(text, "  File \"{file}\", line {line}, in {function}").map_err(unwritten)?;
    }
    Ok(text)
}

async fn all_stacks(near: &Live<'_>) -> Step<String> {
    let frames = own(near, "sys._current_frames").part_of("", ()).await?;
    let mut names = Vec::new();
    for thread in own(near, "threading.enumerate")
        .part_of("", ())
        .await?
        .items()
        .await?
    {
        let ident: Value = thread.field("ident").await?;
        names.push((ident, thread.field::<Value>("name").await?));
    }
    let most: usize = own(near, "_STDERR_STACK_THREADS").field("").await?;
    let mut text = "--- Python thread stacks (innermost frame last) ---\n".to_owned();
    let all = pairs(&frames).await?;
    for (ident, frame) in all.iter().take(most) {
        let name = names.iter().rev().find(|(known, _)| known == ident);
        let name = name.map_or("None", |(_, name)| name.as_str().unwrap_or("None"));
        let number = ident.as_u64().unwrap_or_default();
        writeln!(text, "\nThread {number:#x} ({name}):").map_err(unwritten)?;
        if let Some(frame) = frame {
            text += &own(near, "_format_frame_stack")
                .call::<String>("", [frame])
                .await?;
        }
    }
    if all.len() > most {
        writeln!(text, "\n({} more threads not shown)", all.len() - most).map_err(unwritten)?;
    }
    Ok(text)
}

fn unwritten(error: fmt::Error) -> HermesError {
    HermesError::new("builtins:ValueError", error.to_string())
}

async fn write(path: &Live<'_>, delay: &Value, event: &str) -> Step<()> {
    let pid: Value = own(path, "os.getpid").call("", ()).await?;
    let now = own(path, "datetime.now")
        .part_of("", [own(path, "UTC")])
        .await?;
    let now: Value = now.call("isoformat", ()).await?;
    let snapshot = path.given("snapshot");
    let snapshot = if snapshot.is_true().await? {
        json!(snapshot)
    } else {
        json!({})
    };
    let mut header = json!({
        "event": event, "pid": pid, "delay_s": delay, "fired_at": now, "snapshot": snapshot,
    });
    let mut section = String::new();
    if let Some(ident) = path.given("loop_thread_id").child("").await? {
        header["monitored_loop_thread_id"] = json!(ident);
        header["monitored_loop_thread_name"] = own(path, "_thread_name").call("", [&ident]).await?;
        section = own(path, "_format_loop_thread_section")
            .call("", [ident])
            .await?;
    }
    if let Some(folder) = path.child("parent").await? {
        let made = folder.call_named::<IgnoredAny>(
            "mkdir",
            (),
            json!({"parents": true, "exist_ok": true}),
        );
        if let Err(error) = made.await
            && !is_a(path, &error, &["builtins:OSError"]).await?
        {
            return Err(error);
        }
    }
    except(into_file(path, &header, &section).await)?.ok();
    except(into_output(path, delay, event, &pid, &section).await)?.ok();
    Ok(())
}

async fn into_file(path: &Live<'_>, header: &Value, section: &str) -> Step<()> {
    let open = path.other("builtins:open");
    let scope = open
        .open("", (path, "a"), json!({"encoding": "utf-8"}))
        .await?;
    let file = scope.object()?;
    let done = async {
        let text = path.other("json:dumps");
        let text: String = text
            .call_named(
                "",
                [header],
                json!({"default": Object::name("builtins:str")}),
            )
            .await?;
        for text in [
            format!("{text}\n{section}"),
            "--- faulthandler dump (all threads) ---\n".to_owned(),
        ] {
            say(&file, &text).await?;
        }
        let dump = own(path, "faulthandler.dump_traceback");
        let about = json!({"file": file, "all_threads": true});
        if except(dump.call_named::<IgnoredAny>("", (), about).await)?.is_err() {
            file.call::<IgnoredAny>("write", ["(faulthandler.dump_traceback failed)\n"])
                .await?;
        }
        say(&file, "--- end dump ---\n").await
    };
    scope.leave(done.await).await
}

/// The service of the computer gets this output. Not the module `faulthandler`: while it writes, nothing else in the
/// program works, so a full pipe would stop also the guard.
async fn into_output(
    path: &Live<'_>,
    delay: &Value,
    event: &str,
    pid: &Value,
    section: &str,
) -> Step<()> {
    let output = own(path, "sys.stderr");
    let (event, delay) = (event.replace('_', " "), as_float(delay).unwrap_or_default());
    say(
        &output,
        &format!(
            "Gateway {event} after {delay:.0}s (pid={pid}); dumping all thread stacks.\n{section}"
        ),
    )
    .await?;
    let stacks: String = own(path, "_format_thread_stacks").call("", ()).await?;
    say(&output, &stacks).await
}

/// Writes the text, and leaves nothing of it in the memory of the program.
async fn say(file: &Live<'_>, text: &str) -> Step<()> {
    file.call::<IgnoredAny>("write", [text]).await?;
    file.call::<IgnoredAny>("flush", ()).await.map(drop)
}
