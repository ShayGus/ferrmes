//! A screen in the place where the commands of the bot run, such as a container: `bots.desktop.sandbox_host`.

use std::{fs, path::PathBuf, sync::LazyLock};

use ferrmes_commands::{commands::quoting::quote, function};
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::{
    loose::{Float, split_lines, to_text},
    python::{first_letters, is_printable, pattern, quoted, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::plain,
        values::{Bytes, HermesPath, Set, Tuple, is_true},
    },
    skins::texts,
    step::{Step, is_a, read},
};

/// The user of the screen in the image of Hermes.
const USER: &str = "pn";
const IMAGE: &str = "nousresearch/hermes-sandbox:desktop";
const PROGRAMS: &str =
    "Xvnc xfwm4 xfce4-panel xfdesktop xfsettingsd dbus-run-session xauth xdpyinfo xprop";

/// The only names that count in the file of the screen.
const NAMES: [&str; 6] = [
    "DISPLAY",
    "XAUTHORITY",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
];

static NUMBER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^:[0-9]+(\.[0-9]+)?$"));

pub const RULES: &[Rule] = &[
    function!("bots.desktop.sandbox_host:plugin_image_advice", |call| {
        let backend: Option<String> = call.get("backend")?;
        advice(&near(&call), backend.as_deref()).await
    }),
    function!("bots.desktop.sandbox_host:_marker", |call| {
        let home = "bots.desktop.sandbox_host:get_hermes_home";
        near(&call)
            .function::<HermesPath>(home, ())
            .await
            .map(|home| HermesPath {
                path: home.path.join("bot-desktop").join("sandbox.json"),
            })
    }),
    function!("bots.desktop.sandbox_host:_read_marker", |call| {
        read_marker(&near(&call)).await
    }),
    function!("bots.desktop.sandbox_host:marker_sandbox_alive", |call| {
        let marker: Value = call.get("marker")?;
        let marker = texts(&marker).unwrap_or_default();
        is_alive(&near(&call), &marker).await
    }),
    function!("bots.desktop.sandbox_host:_remote_dir", |call| {
        let profile: String = call.get("profile")?;
        let near = near(&call);
        let temp = near.other("terminal_backends.streams:sandbox_temp_dir");
        temp.call::<String>("", [near.given("env")])
            .await
            .map(|temp| {
                let temp = temp.trim_end_matches('/');
                format!("{temp}/hermes-bot-desktop/{profile}")
            })
    }),
    function!("bots.desktop.sandbox_host:_user_for", |call| {
        user(&Live::argument(&call, "env")).await
    }),
    function!("bots.desktop.sandbox_host:missing_binaries", |call| {
        missing(&Live::argument(&call, "env")).await
    }),
    function!("bots.desktop.sandbox_host:_published", |call| {
        let folder: String = call.get("rdir")?;
        published(&Live::argument(&call, "env"), &folder).await
    }),
    plain!(
        "bots.desktop.sandbox_host:_valid_published",
        &[],
        |call, key: String, value: String| { is_valid(&key, &value) }
    ),
    function!("bots.desktop.sandbox_host:parse_published", |call| {
        let text: String = call.get("text")?;
        parse(&near(&call), &text).await
    }),
    function!("bots.desktop.sandbox_host:published_env", |call| {
        let shell = Live::argument(&call, "env");
        async {
            let folder = folder(&shell).await?;
            let read = "bots.desktop.sandbox_host:_published";
            shell.function::<Value>(read, (&shell, folder)).await
        }
        .await
    }),
    function!("bots.desktop.sandbox_host:stop", |call| {
        stop(&Live::argument(&call, "env")).await
    }),
];

fn near(call: &Call) -> Live<'_> {
    Live::name(call, "bots.desktop.sandbox_host:_ALIVE_CACHE")
}

/// How a place of a plugin gets the programs of the screen. Such a plugin has its own setting for the image.
async fn advice(near: &Live<'_>, backend: Option<&str>) -> Step<Option<String>> {
    let Some(backend) = backend.filter(|backend| !backend.is_empty()) else {
        return Ok(None);
    };
    let known = near.other("terminal_backends.config:_BUILTIN_BACKENDS");
    if known.call("__contains__", [backend]).await? {
        return Ok(None);
    }
    Ok(Some(format!(
        "give the {backend} plugin's sandbox the desktop stack through the plugin's own image setting ({IMAGE} has it)"
    )))
}

/// The file that says in which place the screen is.
pub(super) async fn marker(near: &Live<'_>) -> Step<PathBuf> {
    let path: HermesPath = near
        .function("bots.desktop.sandbox_host:_marker", ())
        .await?;
    Ok(path.path)
}

async fn read_marker(near: &Live<'_>) -> Step<Value> {
    let text = fs::read_to_string(marker(near).await?).unwrap_or_default();
    let data = crate::python::parse(&text).unwrap_or_else(|_| json!({}));
    Ok(crate::rules::values::Plain(data).into())
}

/// Whether the place in the marker still exists. Only a container of Docker can answer from outside, and its answer
/// counts for five seconds.
async fn is_alive(near: &Live<'_>, marker: &Map<String, Value>) -> Step<bool> {
    let Some(container) = marker.get("container").filter(|name| is_true(name)) else {
        return Ok(true);
    };
    let clock = "bots.desktop.sandbox_host:time.monotonic";
    let now: Float = near.function(clock, ()).await?;
    let known: Option<Tuple<(Float, bool)>> = near.call("get", [container]).await?;
    if let Some(Tuple {
        items: (at, is_alive),
    }) = known
        && now.0 - at.0 < 5.0
    {
        return Ok(is_alive);
    }
    let docker = marker.get("docker").filter(|name| is_true(name));
    let docker = docker.cloned().unwrap_or_else(|| "docker".into());
    let command = json!([docker, "inspect", "-f", "{{.State.Running}}", container]);
    let named = json!({
        "capture_output": true, "text": true, "timeout": 15, "check": false,
        "stdin": near.other("subprocess:DEVNULL"),
    });
    let run = near.other("bots.desktop.sandbox_host:subprocess.run");
    let is_alive = match run.part_of_named("", [command], named).await {
        Ok(done) => {
            let Tuple {
                items: (code, text),
            }: Tuple<(i64, String)> = read(&done, &["returncode", "stdout"]).await?;
            code == 0 && strip(&text) == "true"
        }
        Err(error) => {
            let classes = ["builtins:OSError", "subprocess:TimeoutExpired"];
            if !is_a(near, &error, &classes).await? {
                return Err(error);
            }
            false
        }
    };
    let items = (now.0, is_alive);
    near.put("", container, Tuple { items }).await?;
    Ok(is_alive)
}

/// Runs a command in the place of the screen. It gives the code at its end and what it wrote.
async fn run(shell: &Live<'_>, command: impl Serialize, named: Value) -> Step<(i64, String)> {
    let run = shell.other("terminal_backends.streams:run_in");
    let done = run.part_of_named("", (shell, command), named).await?;
    let Tuple {
        items: (code, Bytes(output)),
    }: Tuple<(i64, Bytes)> = read(&done, &["returncode", "stdout"]).await?;
    Ok((code, String::from_utf8_lossy(&output).into_owned()))
}

/// The same with a script of `bash` and the user of the screen.
async fn script(shell: &Live<'_>, script: &str, time: i64) -> Step<(i64, String)> {
    let find = "bots.desktop.sandbox_host:_user_for";
    let user: Value = shell.function(find, [shell]).await?;
    run(
        shell,
        ["bash", "-c", script],
        json!({"user": user, "timeout": time}),
    )
    .await
}

/// The user of the screen, when the place has one. The answer stays with the place.
async fn user(shell: &Live<'_>) -> Step<Value> {
    if let Some(known) = shell.known_field::<Value>("_bd_desktop_user").await? {
        return Ok(known);
    }
    let (code, _) = run(shell, ["id", "-u", USER], json!({"timeout": 15})).await?;
    let user = if code == 0 { USER.into() } else { Value::Null };
    shell.set("_bd_desktop_user", &user).await?;
    Ok(user)
}

async fn folder(shell: &Live<'_>) -> Step<String> {
    let find = "bots.desktop.sandbox_host:_remote_dir";
    shell.function(find, (shell, shell.given("profile"))).await
}

/// The programs that the screen needs and that are not there.
async fn missing(shell: &Live<'_>) -> Step<Vec<String>> {
    let look =
        format!("for b in {PROGRAMS}; do command -v \"$b\" >/dev/null 2>&1 || echo \"$b\"; done");
    let (_, output) = script(shell, &look, 20).await?;
    Ok(crate::python::words(&output).map(Into::into).collect())
}

/// What the start of the screen wrote into its file, while the screen runs.
async fn published(shell: &Live<'_>, folder: &str) -> Step<Value> {
    let folder = quote(folder);
    let look = format!(
        "kill -0 $(cat {folder}/launcher.pid 2>/dev/null) 2>/dev/null && test -S {folder}/rfb.sock && cat {folder}/env"
    );
    let (code, output) = script(shell, &look, 15).await?;
    if code != 0 {
        return Ok(json!({}));
    }
    let read = "bots.desktop.sandbox_host:parse_published";
    shell.function(read, [output]).await
}

fn is_valid(name: &str, value: &str) -> bool {
    NAMES.contains(&name)
        && !value.is_empty()
        && value.chars().all(is_printable)
        && (name != "DISPLAY" || NUMBER.is_match(value))
}

/// The names and values in the file of the screen. The place can write anything there, so only known names count.
async fn parse(near: &Live<'_>, text: &str) -> Step<Map<String, Value>> {
    let mut values = Map::new();
    for line in split_lines(text) {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let (name, value) = (strip(name), strip(value));
        if is_valid(name, value) {
            values.insert(name.into(), value.into());
            continue;
        }
        // The log gets each name one time, and never the value.
        let name = quoted(first_letters(name, 64));
        let known = near.other("bots.desktop.sandbox_host:_REPORTED_DROPS");
        let reported: Set<String> = known.field("").await?;
        if reported.items.len() < 64 && !reported.items.contains(&name) {
            known.call::<Value>("add", [&name]).await?;
            let text = "Bot Desktop: ignored %s in the sandbox screen's env file (not a key the launcher writes, or \
                        not a valid value for it)";
            near.other("bots.desktop.sandbox_host:logger")
                .call::<Value>("warning", (text, name))
                .await?;
        }
    }
    if !values.contains_key("DISPLAY") {
        values.clear();
    }
    Ok(values)
}

/// Ends all programs of the screen. It says whether one of them ran.
async fn stop(shell: &Live<'_>) -> Step<bool> {
    let folder = folder(shell).await?;
    let (all, folder) = (quote(&format!("{folder}/")), quote(&folder));
    let end = format!(
        r#"
live=0
p=$(cat {folder}/launcher.pid 2>/dev/null)
if [ -n "$p" ] && kill -0 "$p" 2>/dev/null; then live=1; kill -TERM -- -"$p" 2>/dev/null || kill -TERM "$p" 2>/dev/null; fi
for pid in $(pgrep -f -- {all} 2>/dev/null); do [ "$pid" != "$$" ] && {{ live=1; kill -TERM "$pid" 2>/dev/null; }}; done
sleep 0.5
for pid in $(pgrep -f -- {all} 2>/dev/null); do [ "$pid" != "$$" ] && kill -KILL "$pid" 2>/dev/null; done
rm -f {folder}/env {folder}/launcher.pid {folder}/rfb.sock
[ "$live" = 1 ]
"#
    );
    let (code, _) = script(shell, &end, 30).await?;
    remove(&marker(shell).await?)?;
    Ok(code == 0)
}

/// Deletes a file that can be missing.
pub(super) fn remove(file: &std::path::Path) -> Step<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(HermesError::os(&error)),
        _ => Ok(()),
    }
}

/// The advice for the person when the image has no screen.
pub(super) async fn image_advice(near: &Live<'_>, backend: &str) -> Step<String> {
    let find = "bots.desktop.sandbox_host:plugin_image_advice";
    let advice: Option<String> = near.function(find, [backend]).await?;
    Ok(advice.unwrap_or_else(|| {
        format!(
            "use {IMAGE} as terminal.{backend}_image (the default sandbox base plus the desktop stack)"
        )
    }))
}

/// A value as text, or `None` for nothing.
pub(super) fn text_of(values: &Map<String, Value>, name: &str) -> Option<String> {
    values.get(name).filter(|value| is_true(value)).map(to_text)
}
