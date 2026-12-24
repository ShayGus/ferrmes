//! The state of the screen, and its end when nobody uses it: `bots.desktop.runtime`.

use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use ferrmes_commands::function;
use serde_json::{Map, Value, json};

use super::{
    is_number,
    lease::locked,
    memory::Memory,
    place::{Place, TERMINAL, place},
    processes, read,
    sandbox::{self, remove, text_of},
    settings,
};
use crate::{
    loose::{Float, split_lines},
    python::{number, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::plain,
        values::{HermesPath, Record, Tuple, is_true},
    },
    skins::texts,
    step::{Step, except, is_a, new},
};

const PROGRAMS: [&str; 10] = [
    "Xvnc",
    "xfwm4",
    "xfce4-panel",
    "xfdesktop",
    "xfsettingsd",
    "dbus-run-session",
    "xauth",
    "xdpyinfo",
    "setxkbmap",
    "xprop",
];

/// A person that does not come back keeps the screen for so many times the usual time, and never less than ten minutes.
const TIMES_FOR_PERSON: f64 = 4.0;
const LEAST_FOR_PERSON: f64 = 600.0;

/// A program and the time of its start.
type Program = (i32, Float);

macro_rules! name {
    ($name:literal) => {
        concat!("bots.desktop.runtime:", $name)
    };
}

pub const RULES: &[Rule] = &[
    function!(name!("state_dir"), |call| {
        let home = near(&call).function::<HermesPath>(name!("get_hermes_home"), ());
        home.await.map(|home| HermesPath {
            path: home.path.join("bot-desktop"),
        })
    }),
    plain!(name!("is_supported_host"), &[], || {
        cfg!(target_os = "linux")
    }),
    plain!(name!("is_root"), &[], || {
        rustix::process::geteuid().is_root()
    }),
    function!(name!("missing_binaries"), |call| {
        let find = near(&call).other(name!("shutil.which"));
        async {
            let mut missing = Vec::new();
            for program in PROGRAMS {
                if find.call::<Value>("", [program]).await?.is_null() {
                    missing.push(program);
                }
            }
            Ok::<_, HermesError>(missing)
        }
        .await
    }),
    function!(name!("package_manager"), |call| {
        let find = near(&call).other(name!("shutil.which"));
        async {
            for (program, name) in [("apt-get", "apt"), ("dnf", "dnf"), ("pacman", "pacman")] {
                if is_true(&find.call::<Value>("", [program]).await?) {
                    return Ok(Some(name));
                }
            }
            Ok::<_, HermesError>(None)
        }
        .await
    }),
    function!(name!("install_command"), |call| {
        install(&near(&call)).await
    }),
    plain!(name!("_read"), &[], |call, path: HermesPath| read(
        &path.path
    )),
    function!(name!("_launcher_identity"), |call| {
        launcher(&near(&call)).await.map(|program| {
            program.map(|items| Tuple {
                items: (items.0, items.1.0),
            })
        })
    }),
    function!(name!("_launcher_pid"), |call| {
        launcher(&near(&call))
            .await
            .map(|program| program.map(|program| program.0))
    }),
    function!(name!("_x_lock_pid"), |call| {
        let number: i64 = call.get("num")?;
        lock_pid(&near(&call), number).await
    }),
    function!(name!("_reap_orphaned_server"), |call| {
        let folder: HermesPath = call.get("sd")?;
        end_lost_server(&near(&call), &folder.path).await
    }),
    function!(name!("idle_seconds"), |call| { idle(&near(&call)).await }),
    function!(name!("idle_stop_seconds"), |call| {
        most_idle(&near(&call)).await
    }),
    function!(name!("_idle_due"), |call| {
        let program: Option<Tuple<Program>> = call.get("launcher")?;
        due(&near(&call), program.map(|program| program.items)).await
    }),
    function!(name!("stop_if_idle"), |call| {
        stop_if_idle(&near(&call)).await
    }),
    function!(STILL_DUE, |call| {
        let near = near(&call);
        async {
            // First the control, then the time. So a person who takes it between the two keeps it.
            let get = near.other("bots.desktop.lease:get");
            let lease = get.part_of("", ()).await?;
            near.given("held").put("", "lease", lease).await?;
            let idle = near.other(name!("_idle_due"));
            let idle: Value = idle.call("", [near.given("launcher")]).await?;
            Ok::<_, HermesError>(!idle.is_null())
        }
        .await
    }),
    function!(name!("published_env"), |call| {
        published(&near(&call)).await
    }),
    function!(name!("rfb_socket_path"), |call| {
        socket(&near(&call))
            .await
            .map(|path| path.map(|path| HermesPath { path }))
    }),
    function!(name!("sandbox_screen_running"), |call| {
        is_in_sandbox(&near(&call)).await
    }),
    function!(name!("_owned_sandbox_env"), |call| {
        own_shell(&near(&call)).await.map(|shell| json!(shell))
    }),
    function!(name!("is_running"), |call| {
        env(&near(&call))
            .await
            .map(|env| text_of(&env, "DISPLAY").is_some())
    }),
    function!(name!("geometry"), |call| {
        settings(&near(&call))
            .await
            .map(|settings| text_of(&settings, "geometry").unwrap_or_else(|| "1440x900".into()))
    }),
    function!(name!("status"), |call| {
        status(&near(&call), call.get("profile")?).await
    }),
    function!(name!("_sandbox_status"), |call| {
        let place: Record<Place> = call.get("where")?;
        status_in_sandbox(&near(&call), call.get("profile")?, &place.fields).await
    }),
    function!(name!("_profile_name"), |call| {
        let name = "hermes_cli.profiles:get_active_profile_name";
        let name = near(&call).function::<Option<String>>(name, ()).await;
        except(name).map(|name| {
            let name = name.ok().flatten().filter(|name| !name.is_empty());
            name.unwrap_or_else(|| "default".into())
        })
    }),
    function!(name!("_sandbox_env"), |call| {
        let can_make: bool = call.get("create")?;
        let find = near(&call).other("bots.desktop.placement:terminal_environment");
        find.make_named("", (), json!({"create": can_make}))
            .await
            .map(|shell| json!(shell))
    }),
    function!(name!("_sandbox_published_env"), |call| {
        let near = near(&call);
        async {
            let Some(shell) = shell(&near, false).await? else {
                return Ok(json!({}));
            };
            let read = "bots.desktop.sandbox_host:published_env";
            near.function(read, (shell, profile(&near).await?)).await
        }
        .await
    }),
    function!(name!("stop"), |call| { stop(&near(&call)).await }),
    function!(name!("_stop_locked"), |call| {
        let folder: HermesPath = call.get("sd")?;
        end_screen(&near(&call), &folder.path).await
    }),
];

const STILL_DUE: &str = name!("stop_if_idle.<locals>.still_due");

fn near(call: &Call) -> Live<'_> {
    Live::name(call, name!("logger"))
}

/// The folder of the screen.
async fn folder(near: &Live<'_>) -> Step<PathBuf> {
    let folder: HermesPath = near.function(name!("state_dir"), ()).await?;
    Ok(folder.path)
}

async fn profile(near: &Live<'_>) -> Step<String> {
    near.function(name!("_profile_name"), ()).await
}

/// What the start of the screen wrote into its file.
async fn env(near: &Live<'_>) -> Step<Map<String, Value>> {
    near.function(name!("published_env"), ()).await
}

async fn is_supported(near: &Live<'_>) -> Step<bool> {
    near.function(name!("is_supported_host"), ()).await
}

/// The marker of a screen that is not on this computer.
async fn marker(near: &Live<'_>) -> Step<Option<Map<String, Value>>> {
    let marker: Value = near
        .function("bots.desktop.sandbox_host:_read_marker", ())
        .await?;
    Ok(texts(&marker).filter(|marker| !marker.is_empty()))
}

/// The place where the commands of the bot run. Only `can_make` makes a new one.
async fn shell<'a>(near: &Live<'a>, can_make: bool) -> Step<Option<Live<'a>>> {
    near.other(name!("_sandbox_env"))
        .make_named("", (), json!({"create": can_make}))
        .await
}

/// The command that installs the programs of the screen, as a person writes it.
async fn install(near: &Live<'_>) -> Step<Option<String>> {
    let kind: Option<String> = near.function(name!("package_manager"), ()).await?;
    let Some(kind) = kind else {
        return Ok(None);
    };
    let packages: Vec<String> = near.other(name!("PACKAGES")).call("get", [&kind]).await?;
    let install = match kind.as_str() {
        "apt" => "apt-get install -y --no-install-recommends",
        "dnf" => "dnf install -y",
        _ => "pacman -S --needed --noconfirm",
    };
    let is_root: bool = near.function(name!("is_root"), ()).await?;
    let user = if is_root { "" } else { "sudo " };
    Ok(Some(format!("{user}{install} {}", packages.join(" "))))
}

/// The number and the start time in the file of the program that started the screen.
fn recorded(folder: &Path) -> Option<(i32, String)> {
    let text = read(&folder.join("launcher.pid"))?;
    let (pid, start) = text.split_once(' ')?;
    let pid = Some(pid).filter(|pid| is_number(pid))?.parse().ok()?;
    Some((pid, start.to_owned())).filter(|(_, start)| !start.is_empty())
}

/// The program that started the screen, when it still runs. The same number with another start time is another program.
async fn launcher(near: &Live<'_>) -> Step<Option<Program>> {
    let Some((pid, start)) = recorded(&folder(near).await?) else {
        return Ok(None);
    };
    let start = number(&start.into());
    let is_it = |start: &f64| {
        processes::start(pid).is_some_and(|now| (now - start).abs() < 0.01)
            && processes::is_alive(pid)
    };
    Ok(start.filter(is_it).map(|start| (pid, Float(start))))
}

async fn launcher_pid(near: &Live<'_>) -> Step<Option<i32>> {
    near.function(name!("_launcher_pid"), ()).await
}

/// The program that has the screen with this number.
async fn lock_pid(near: &Live<'_>, number: i64) -> Step<Option<i32>> {
    let folder: HermesPath = near.other(name!("_X_LOCK_DIR")).field("").await?;
    let text = read(&folder.path.join(format!(".X{number}-lock")));
    Ok(text.and_then(|text| text.parse().ok()))
}

/// Ends the server of a screen that lost the program that started it. The caller has the lock.
async fn end_lost_server(near: &Live<'_>, folder: &Path) -> Step<bool> {
    let socket = folder.join("rfb.sock").to_string_lossy().into_owned();
    let is_ours = |command: &[String]| {
        let name = command.first().map(Path::new).and_then(Path::file_name);
        name.is_some_and(|name| name.to_string_lossy().contains("Xvnc"))
            && command.contains(&socket)
    };
    let screen = read(&folder.join("display"));
    let number = screen.as_ref().filter(|number| is_number(number));
    let pid: Option<i32> = match number.and_then(|number| number.parse::<i64>().ok()) {
        Some(number) => near.function(name!("_x_lock_pid"), [number]).await?,
        None => None,
    };
    let pid = pid.filter(|pid| processes::is_alive(*pid));
    let Some(pid) = pid.or_else(|| processes::find(is_ours)) else {
        return Ok(false);
    };
    let group = rustix::process::Pid::from_raw(pid)
        .and_then(|pid| rustix::process::getpgid(Some(pid)).ok())
        .map(|group| group.as_raw_nonzero().get());
    let (Some(group), Some(command)) = (group, processes::command(pid)) else {
        return Ok(false);
    };
    let launcher = recorded(folder).map(|(pid, _)| pid);
    if Some(group) != launcher && !is_ours(&command) {
        // Another server took the number.
        return Ok(false);
    }
    let text = "Bot Desktop launcher %s is gone but its X server (pid %s) survived on :%s; reaping";
    near.call::<Value>(
        "warning",
        (text, launcher, pid, screen.as_deref().unwrap_or("?")),
    )
    .await?;
    let end = near.other(name!("_kill_group_then_wait"));
    let group = Some(group).filter(|group| Some(*group) == launcher);
    end.call::<Value>("", (group, pid)).await?;
    if let Some(screen) = screen {
        let folder: HermesPath = near.other(name!("_X_LOCK_DIR")).field("").await?;
        remove(&folder.path.join(format!(".X{screen}-lock")))?;
    }
    for name in ["launcher.pid", "env", "rfb.sock"] {
        remove(&folder.join(name))?;
    }
    Ok(true)
}

/// The seconds since somebody used the screen.
async fn idle(near: &Live<'_>) -> Step<Option<f64>> {
    let folder = folder(near).await?;
    let time = ["activity", "env"].into_iter().find_map(|name| {
        let time = fs::metadata(folder.join(name)).ok()?.modified().ok()?;
        time.duration_since(UNIX_EPOCH).ok()
    });
    let Some(time) = time else {
        return Ok(None);
    };
    let now: Float = near.function(name!("time.time"), ()).await?;
    Ok(Some((now.0 - time.as_secs_f64()).max(0.0)))
}

/// After how many seconds without use the screen ends. 0 is never.
async fn most_idle(near: &Live<'_>) -> Step<f64> {
    let settings = settings(near).await?;
    let minutes = settings.get("idle_stop_minutes").and_then(|minutes| {
        let float = serde_json::from_value::<Float>(minutes.clone()).ok();
        float.map(|float| float.0).or_else(|| number(minutes))
    });
    let seconds = minutes.unwrap_or(30.0) * 60.0;
    Ok(if seconds.is_finite() && seconds > 0.0 {
        seconds
    } else {
        0.0
    })
}

/// How long nobody used the screen, when it is time to end it. `program` names the one screen that counts.
async fn due(near: &Live<'_>, program: Option<Program>) -> Step<Option<f64>> {
    let most: Float = near.function(name!("idle_stop_seconds"), ()).await?;
    if most.0 <= 0.0 || !near.function::<bool>(name!("is_running"), ()).await? {
        return Ok(None);
    }
    if let Some((pid, start)) = program {
        let now: Option<Tuple<Program>> = near.function(name!("_launcher_identity"), ()).await?;
        let is_it =
            |now: &Tuple<Program>| now.items.0 == pid && (now.items.1.0 - start.0).abs() < 0.01;
        if !now.as_ref().is_some_and(is_it) {
            return Ok(None);
        }
    }
    let idle: Option<Float> = near.function(name!("idle_seconds"), ()).await?;
    let Some(idle) = idle.filter(|idle| idle.0 >= most.0) else {
        return Ok(None);
    };
    let lease = near.other("bots.desktop.lease:get").part_of("", ()).await?;
    let holder: Value = lease.field("holder").await?;
    let is_kept = holder == "human" && idle.0 < (most.0 * TIMES_FOR_PERSON).max(LEAST_FOR_PERSON);
    Ok((!is_kept).then_some(idle.0))
}

async fn stop_if_idle(near: &Live<'_>) -> Step<bool> {
    let program = near.given("launcher");
    let idle: Option<Float> = near.function(name!("_idle_due"), [&program]).await?;
    let Some(idle) = idle else {
        return Ok(false);
    };
    // The last look at the control, from inside of `stop`.
    let held = near.other("builtins:dict").part_of("", ()).await?;
    let known = json!({"launcher": program, "held": held});
    let still_due = near.callback(STILL_DUE, known, &[]).await?;
    let text = "Bot Desktop for profile %s idle for %.0f min; stopping";
    near.call::<Value>("info", (text, profile(near).await?, idle.0 / 60.0))
        .await?;
    let stop = near.other(name!("stop"));
    let is_done: Value = stop
        .call_named("", (), json!({"still_due": still_due}))
        .await?;
    if !is_true(&is_done) {
        return Ok(false);
    }
    let Some(lease) = held.make("get", ["lease"]).await? else {
        return Ok(true);
    };
    let lease: Record<Map<String, Value>> = lease.field("").await?;
    let lease = lease.fields;
    if lease["holder"] == "human" {
        // The person did not come back. Without this, the bot could not use the next screen.
        let give = near.other("bots.desktop.lease:release");
        let named = json!({"epoch": lease["epoch"]});
        let given = give
            .call_named::<Value>("", [&lease["viewer_id"]], named)
            .await;
        if let Err(error) = given {
            if !is_a(near, &error, &["builtins:OSError"]).await? {
                return Err(error);
            }
            let text =
                "Bot Desktop for profile %s stopped, but its abandoned lease was not released: %s";
            near.call::<Value>("warning", (text, profile(near).await?, &error))
                .await?;
        }
    }
    Ok(true)
}

async fn published(near: &Live<'_>) -> Step<Value> {
    if marker(near).await?.is_some() {
        return near.function(name!("_sandbox_published_env"), ()).await;
    }
    let mut values = Map::new();
    if launcher_pid(near).await?.is_some() {
        let text = read(&folder(near).await?.join("env")).unwrap_or_default();
        for line in split_lines(&text) {
            if let Some((name, value)) = line.split_once('=') {
                values.insert(strip(name).into(), strip(value).into());
            }
        }
    }
    Ok(Value::Object(values))
}

/// The socket of the picture. A screen in another place has none here.
async fn socket(near: &Live<'_>) -> Step<Option<PathBuf>> {
    if marker(near).await?.is_some() {
        return Ok(None);
    }
    let socket = folder(near).await?.join("rfb.sock");
    let is_up = launcher_pid(near).await?.is_some() && socket.exists();
    Ok(is_up.then_some(socket))
}

async fn is_marked_alive(near: &Live<'_>, marker: &Map<String, Value>) -> Step<bool> {
    let look = "bots.desktop.sandbox_host:marker_sandbox_alive";
    near.function(look, [marker]).await
}

/// Whether the screen is up in another place. When that place is gone, its marker goes too.
async fn is_in_sandbox(near: &Live<'_>) -> Step<bool> {
    let Some(marker) = marker(near).await? else {
        return Ok(false);
    };
    if shell(near, false).await?.is_some() || is_marked_alive(near, &marker).await? {
        return Ok(true);
    }
    remove(&sandbox::marker(near).await?)?;
    Ok(false)
}

/// The place of the screen in the marker. It never makes one for a screen that is not there.
async fn own_shell<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    let Some(marker) = marker(near).await? else {
        return Ok(None);
    };
    if let Some(shell) = shell(near, false).await? {
        return Ok(Some(shell));
    }
    if is_marked_alive(near, &marker).await? {
        return shell(near, true).await;
    }
    Ok(None)
}

async fn status(near: &Live<'_>, name: Option<String>) -> Step<Value> {
    let place = near
        .other("bots.desktop.placement:resolve")
        .part_of("", ())
        .await?;
    let kind: String = place.field("where").await?;
    if kind == TERMINAL || marker(near).await?.is_some() {
        // A screen that runs stays where it is, also after a change of the settings.
        let status = near.other(name!("_sandbox_status"));
        return status
            .make("", (name, place))
            .await
            .map(|status| json!(status));
    }
    let is_supported = is_supported(near).await?;
    let missing: Vec<String> = if is_supported {
        near.function(name!("missing_binaries"), ()).await?
    } else {
        PROGRAMS.map(Into::into).into()
    };
    let pid = launcher_pid(near).await?;
    let env = env(near).await?;
    let is_running = pid.is_some() && text_of(&env, "DISPLAY").is_some();
    let info = near.other("bots.desktop.resources:memory_info");
    let info = if is_supported {
        info.make("", ()).await?
    } else {
        None
    };
    let memory = match &info {
        Some(info) => info.field::<Record<Memory>>("").await?.fields,
        None => Memory::default(),
    };
    let socket: Option<HermesPath> = near.function(name!("rfb_socket_path"), ()).await?;
    let install: Value = if missing.is_empty() {
        Value::Null
    } else {
        near.function(name!("install_command"), ()).await?
    };
    let browser: Value = if is_supported {
        near.function("browser.desktop_profile:executable", ())
            .await?
    } else {
        Value::Null
    };
    // Too little memory stops only a new screen.
    let blocker: Value = if is_running || !missing.is_empty() || !is_supported {
        Value::Null
    } else {
        near.function("bots.desktop.resources:memory_blocker", [info])
            .await?
    };
    Ok(new(
        name!("DesktopStatus"),
        (),
        json!({
            "profile": name_of(near, name).await?,
            "supported": is_supported,
            "installed": missing.is_empty(),
            "missing": missing,
            "running": is_running,
            "pid": pid,
            "display": env.get("DISPLAY"),
            "socket": socket.map(|socket| socket.path.to_string_lossy().into_owned()),
            "geometry": near.function::<String>(name!("geometry"), ()).await?,
            "install_command": install,
            "browser": browser,
            "blocker": blocker,
            "memory_available_mb": memory.free,
            "memory_limit_mb": memory.limit,
        }),
    ))
}

async fn name_of(near: &Live<'_>, name: Option<String>) -> Step<String> {
    match name.filter(|name| !name.is_empty()) {
        Some(name) => Ok(name),
        None => profile(near).await,
    }
}

/// The state of a screen in another place. Before that place exists nobody knows what it has.
async fn status_in_sandbox(near: &Live<'_>, name: Option<String>, place: &Place) -> Step<Value> {
    let shell = match near.other(name!("_owned_sandbox_env")).make("", ()).await? {
        Some(shell) => Some(shell),
        None => shell(near, false).await?,
    };
    let (missing, env): (Vec<String>, Map<String, Value>) = match &shell {
        Some(shell) => {
            let missing = "bots.desktop.sandbox_host:missing_binaries";
            let missing = near.function(missing, [shell]).await?;
            let read = "bots.desktop.sandbox_host:published_env";
            let name = name_of(near, name.clone()).await?;
            (missing, near.function(read, (shell, name)).await?)
        }
        None => (Vec::new(), Map::new()),
    };
    let backend = &place.backend;
    let (mut blocker, mut new_image) = (None, Value::Null);
    if !missing.is_empty() {
        let advice = sandbox::image_advice(near, backend).await?;
        let first = crate::python::first_letters(&advice, 1);
        blocker = Some(format!(
            "The terminal backend's sandbox image lacks {}. {}{}, or set bot_desktop.placement: gateway.",
            missing.join(", "),
            first.to_uppercase(),
            &advice[first.len()..],
        ));
        let look = near.other("hermes_cli.sandbox_image_switch:pending");
        if backend == "docker"
            && let Some(change) = look.make("", ()).await?
        {
            let names = ["current_image", "target_image"];
            let Tuple { items: (now, next) }: Tuple<(String, String)> =
                crate::step::read(&change, &names).await?;
            let containers: Vec<Value> = change.field("containers").await?;
            new_image = json!({
                "current_image": now, "target_image": next, "containers": containers.len(),
            });
            blocker = Some(format!(
                "Your sandbox container still runs {now}, which has no desktop. Switch it to {next}: files in /root \
                 and /workspace stay, packages installed inside the container are reinstalled on demand."
            ));
        }
    }
    Ok(new(
        name!("DesktopStatus"),
        (),
        json!({
            "profile": name_of(near, name).await?,
            "supported": true,
            "installed": true,
            "missing": missing,
            "running": text_of(&env, "DISPLAY").is_some(),
            "pid": null,
            "display": env.get("DISPLAY"),
            "socket": null,
            "geometry": near.function::<String>(name!("geometry"), ()).await?,
            "install_command": null,
            "browser": null,
            "blocker": blocker,
            "memory_available_mb": null,
            "memory_limit_mb": null,
            "placement": format!("{TERMINAL}:{backend}"),
            "image_switch": new_image,
        }),
    ))
}

/// Ends the screen. `still_due` can stop that at the last moment. It says whether there was a screen.
async fn stop(near: &Live<'_>) -> Step<bool> {
    let still_due = near.given_or_none("still_due");
    let is_kept = async || match &still_due {
        Some(still_due) => still_due
            .call("", ())
            .await
            .map(|is_due: Value| !is_true(&is_due)),
        None => Ok::<_, HermesError>(false),
    };
    if marker(near).await?.is_some() || place(near).await?.kind == TERMINAL {
        if is_kept().await? {
            return Ok(false);
        }
        // The marker names the place of the screen, and the settings can be new.
        let is_done = match near.other(name!("_owned_sandbox_env")).make("", ()).await? {
            Some(shell) => {
                let stop = "bots.desktop.sandbox_host:stop";
                let done: Value = near.function(stop, (shell, profile(near).await?)).await?;
                is_true(&done)
            }
            None => false,
        };
        remove(&sandbox::marker(near).await?)?;
        let folder = folder(near).await?;
        for name in ["env", "activity"] {
            remove(&folder.join(name))?;
        }
        return Ok(is_done);
    }
    if !is_supported(near).await? {
        return Ok(false);
    }
    let folder = folder(near).await?;
    fs::create_dir_all(&folder).map_err(|error| HermesError::os(&error))?;
    let _lock = locked(folder.join("start.lock"))
        .await
        .map_err(|error| HermesError::os(&error))?;
    if is_kept().await? {
        let text = "Bot Desktop for profile %s changed while the idle stop waited; kept";
        near.call::<Value>("info", (text, profile(near).await?))
            .await?;
        return Ok(false);
    }
    end_screen(near, &folder).await
}

/// Ends the programs of the screen on this computer. The caller has the lock.
async fn end_screen(near: &Live<'_>, folder: &Path) -> Step<bool> {
    let Some(pid) = launcher_pid(near).await? else {
        let is_done = end_lost_server(near, folder).await?;
        remove(&folder.join("env"))?;
        return Ok(is_done);
    };
    // The programs of the screen are all in the group of the first one.
    let end = near.other(name!("_kill_group_then_wait"));
    end.call_named::<Value>("", (pid, pid), json!({"grace": 5.0}))
        .await?;
    for name in ["launcher.pid", "env", "activity", "idle-watch.out"] {
        remove(&folder.join(name))?;
    }
    Ok(true)
}
