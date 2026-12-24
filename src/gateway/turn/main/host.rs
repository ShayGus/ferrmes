//! One gateway for the whole computer: who owns it, when a new one takes over, and when it must not start.

use serde_json::{Value, json};

use super::super::tools::{attributes, or_log, quiet, sleep, tell};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::{Dictionary, is_dictionary},
    },
    busy::{NONE, made},
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Truth, Tuple, is_true, members},
    },
};

const HOME: &str = "gateway.run:get_hermes_home";
const ROLE: &str = "gateway.host_rendezvous:ROLE_GATEWAY";
const NAME_OF: &str = "gateway.host_attach:profile_name_for_home";
const OWNER: &str = "gateway.host_attach:host_gateway";
const DECIDE_ALONE: &str = "gateway.host_attach:standalone_attach_decision";
const DESCRIBE: &str = "gateway.host_rendezvous:describe";
const CONFLICT: &str = "gateway.run:_looks_like_profile_conflict_from_cmdline";
const MIGRATE: &str = "gateway.run:_migrate_command";
const SIGNAL: &str =
    "gateway.run:_start_gateway_make_restart_signal_handler.<locals>.restart_signal_handler";
const OWN: &[&str] = &["runner", "owner", "config"];

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    flow!(
        "gateway.run:_replace_target_belongs_to_other_profile",
        |call, existing_pid: i64| async {
            let near = Live::name(call, OWNER);
            let owner = or_log(
                serves_us(&near, existing_pid).await,
                &format!("host served-set ownership probe failed for PID {existing_pid}"),
            )?;
            if owner == Some(true) {
                return Ok(false);
            }
            // The stop of another program cannot be taken back. Without a proof the answer is no.
            Ok(except(is_foreign(&near, existing_pid).await)?.unwrap_or_else(|_| {
                tracing::warn!(
                    "cross-profile --replace ownership probe failed for PID {existing_pid}; refusing to signal"
                );
                true
            }))
        }
    ),
    flow!(CONFLICT, |call, command: String, our_home: Value| async {
        let near = Live::name(call, "gateway.status:_profile_name_for_home");
        let own: Option<String> = near.call("", [&our_home]).await?;
        let words: Vec<String> = match near.function("shlex:split", [&command]).await {
            Err(error) if is_a(&near, &error, &["builtins:ValueError"]).await? => {
                command.split_whitespace().map(str::to_owned).collect()
            }
            words => words?,
        };
        let named = ["--profile", "-p"];
        let is_other = |name: &str| own.as_deref().is_none_or(|own| own == "default" || own != name);
        if named.into_iter().filter_map(|flag| flag_in(&words, flag)).any(is_other) {
            return Ok(true);
        }
        let home = flag_in(&words, "--hermes-home").or_else(|| {
            let mut words = words.iter().rev();
            words.find_map(|word| word.strip_prefix("HERMES_HOME="))
        });
        let Some(home) = home else {
            return Ok(false);
        };
        let path = |home: Value| made("os.path:normpath", &[home]);
        let places = [path(home.into()), path(our_home)];
        near.function("operator:ne", places).await
    }),
    flow!("gateway.run:_clear_takeover_marker_quiet", |call| async {
        let clear = Live::name(call, "gateway.status:clear_takeover_marker");
        quiet(clear.call::<Value>("", ()).await).map(drop)
    }),
    flow!(
        "gateway.run:_wait_for_pid_exit",
        |call, pid: Value, attempts: u64, delay: Value| async {
            let is_there = Live::name(call, "gateway.status:_pid_exists");
            for _ in 0..attempts {
                if !is_there.says("", [&pid]).await? {
                    return Ok(true);
                }
                sleep(&is_there, &delay).await?;
            }
            Ok(false)
        }
    ),
    flow!(
        "gateway.run:_start_gateway_make_restart_signal_handler",
        |call| async {
            let run = Live::argument(call, "runner");
            run.callback(SIGNAL, json!({"runner": run}), &[]).await
        }
    )
    .keeps(OWN),
    inner!(SIGNAL, |call| async {
        tracing::info!(
            "SIGUSR1 received (systemctl reload / hermes gateway restart): performing a graceful gateway restart — \
             drain active turns, exit, supervisor relaunches. Not an in-process config reload."
        );
        let run = Live::argument(call, "runner");
        let named = json!({"detached": false, "via_service": true});
        run.call_named::<Value>("request_restart", (), named).await.map(drop)
    })
    .keeps(OWN),
    flow!("gateway.run:_claim_host_gateway_role", |call, force: Truth| async {
        claim(&Live::name(call, HOME), force.0).await
    }),
    flow!(MIGRATE, |call| async {
        let command = Live::name(call, "hermes_cli.gateway_migrate:MIGRATE_COMMAND");
        command.field::<Value>("").await
    }),
    flow!("gateway.run:_owner_is_standalone", |call| async {
        let near = Live::name(call, OWNER);
        let line = "standalone-owner probe failed; keeping the second-gateway refusal";
        Ok(or_log(is_alone(&near).await, line)?.unwrap_or_default())
    }),
    flow!("gateway.run:_refuse_second_host_gateway", |call| async {
        let near = Live::name(call, DESCRIBE);
        let owner = match Live::optional(call, "owner") {
            Some(owner) if owner.is_true().await? => near.call("", [owner]).await?,
            _ => "owner unknown (its record is gone)".to_owned(),
        };
        let command: String = near.function(MIGRATE, ()).await?;
        let text = format!(
            "❌ Another gateway already owns this host: {owner}\n   Exactly one gateway per host serves every \
             profile, so this process will not start a\n   second one (it would double-bind this profile's \
             platforms).\n   Fold every profile onto the owner:  {command}\n   Or stop the other gateway first, then \
             start this one.\n   Or start one anyway (skips the host-lock check):  hermes gateway run --force\n   \
             (--replace does not skip this check; it only replaces an owner that serves this profile.)"
        );
        tracing::error!("Refusing to start a second gateway on this host: {owner}");
        Err::<(), _>(refused(&near, text.into()).await?)
    })
    .keeps(OWN),
    flow!("gateway.run:_log_standalone_profiles_at_boot", |call| async {
        let run = Live::argument(call, "runner");
        if except(log_alone(&run).await)?.is_err() {
            tracing::warn!("standalone-profile boot notice failed");
        }
        Ok(())
    })
    .keeps(OWN),
    flow!("gateway.run:_refresh_host_gateway_record", |call| async {
        let run = Live::argument(call, "runner");
        or_log(publish(&run).await, "host gateway record refresh failed").map(drop)
    })
    .keeps(OWN),
    flow!(
        "gateway.run:_host_attach_or_none",
        |call, replace: Value, force: Truth| async {
            if force.0 {
                tracing::warn!("--force: starting a gateway without asking the host owner.");
                return Ok(None);
            }
            attach(&Live::name(call, "gateway.host_attach:decide"), replace).await
        }
    ),
    flow!("gateway.run:start_gateway", |call| async {
        let start = Live::name(call, "gateway.run_bootstrap:start_gateway");
        let args = ["config", "replace", "verbosity", "force", "idle_exit", "sessions_only"];
        start.call::<Value>("", args.map(Object::argument)).await
    })
    .keeps(OWN),
    flow!("gateway.run:_guard_corrupt_user_config", |call| async {
        let check = Live::name(call, "hermes_cli.config:require_parseable_user_config");
        let bad = "hermes_cli.config:InvalidUserConfigError";
        match check.call::<Value>("", ()).await {
            Err(error) if is_a(&check, &error, &[bad]).await? => {
                // With the normal settings the gateway could use keys that the person never chose for it.
                let line = format!("Error: {}", error.text());
                let to = json!({"file": Object::name("sys:stderr")});
                let print = check.other("builtins:print");
                print.call_named::<Value>("", [line], to).await?;
                Err(end(2.into()).because(&error))
            }
            result => result.map(drop),
        }
    }),
];

/// The last value of a flag, such as `--profile name` or `--profile=name`.
fn flag_in<'a>(words: &'a [String], flag: &str) -> Option<&'a str> {
    let mut found = None;
    let mut words = words.iter().peekable();
    while let Some(word) = words.next() {
        if word == flag && words.peek().is_some() {
            found = words.next().map(String::as_str);
        } else if let Some(value) = word
            .strip_prefix(flag)
            .and_then(|rest| rest.strip_prefix('='))
        {
            found = Some(value);
        }
    }
    found
}

/// Whether this program is the gateway of the computer and also serves the profile of now.
async fn serves_us(near: &Live<'_>, pid: i64) -> Done<bool> {
    let Some(owner) = near.make("", ()).await? else {
        return Ok(false);
    };
    let known: Value = owner.field("pid").await?;
    let own: Value = near.function(NAME_OF, [made(HOME, &NONE)]).await?;
    if known != pid || !owner.says("serves", [own]).await? {
        return Ok(false);
    }
    let profiles: Value = owner.field("profiles").await?;
    let profiles: Vec<_> =
        members(&profiles).map_or_default(|names| names.iter().map(str_of).collect());
    let names = if profiles.is_empty() {
        "unknown".into()
    } else {
        profiles.join(", ")
    };
    tracing::warn!(
        "--replace target PID {pid} is the host gateway serving {} profile(s) ({names}); replacing it restarts the \
         host process for all of them.",
        profiles.len()
    );
    Ok(true)
}

/// Whether the record of a program does not prove that it is the gateway of this profile.
async fn is_foreign(near: &Live<'_>, pid: i64) -> Done<bool> {
    let status = |name: &str| near.other(&format!("gateway.status:{name}"));
    let refuse = |reason: String| {
        tracing::warn!("Refusing --replace: {reason}");
        Ok(true)
    };
    let home: Value = status("_get_process_hermes_home").call("", ()).await?;
    let record = made("gateway.status:_get_pid_path", &NONE);
    let record: Value = status("_read_pid_record").call("", [record]).await?;
    if !is_dictionary(&record)
        || !status("_record_looks_like_gateway")
            .says("", [&record])
            .await?
    {
        return refuse(format!(
            "no valid gateway pid record to prove ownership of PID {pid}."
        ));
    }
    let known: Value = status("_pid_from_record").call("", [&record]).await?;
    if known != pid {
        let known = str_of(&known);
        return refuse(format!("pid record names {known}, not target {pid}."));
    }
    let record = Dictionary::or_empty(Some(&record));
    let start = record.value("start_time");
    if !start.is_i64() && !start.is_u64() {
        return Ok(true);
    }
    let now: Value = status("_get_process_start_time").call("", [pid]).await?;
    if now != start {
        return refuse(format!(
            "pid record start-time does not match the live process {pid} (stale/PID-reuse record)."
        ));
    }
    let own = record.value("hermes_home");
    if own.as_str().is_none_or(|own| strip(own).is_empty()) {
        return refuse(format!(
            "pid record predates hermes_home stampings; ownership of PID {pid} unprovable."
        ));
    }
    let shown = str_of(&home);
    if !status("_same_hermes_home").says("", (&own, &home)).await? {
        tracing::error!(
            "Refusing --replace: pid record belongs to a different HERMES_HOME ({}, ours {shown}). Remove the stale \
             PID record or stop the owning profile explicitly.",
            str_of(&own)
        );
        return Ok(true);
    }
    // The words of the start never prove who owns the program, but they can say that it is another profile.
    let line = quiet(
        status("_read_process_cmdline")
            .call::<Value>("", [pid])
            .await,
    )?;
    if let Some(line) = line.filter(is_true)
        && near.function::<bool>(CONFLICT, (line, home)).await?
    {
        tracing::error!(
            "Refusing --replace: target PID {pid} command line explicitly advertises a different profile than \
             HERMES_HOME {shown}."
        );
        return Ok(true);
    }
    Ok(false)
}

/// The end of a start that must not go on. A supervisor tries again later.
async fn refused(near: &Live<'_>, text: Value) -> Done<HermesError> {
    near.function::<Value>("builtins:print", [text]).await?;
    let code = "gateway.restart:GATEWAY_SERVICE_RESTART_EXIT_CODE";
    let code: Value = near.other(code).field("").await?;
    Ok(end(code))
}

/// The end of the program with this number.
fn end(code: Value) -> HermesError {
    HermesError::new("builtins:SystemExit", code.clone()).with("code", code)
}

/// What Hermes decides for a profile that wants a gateway of its own.
struct Verdict {
    result: Value,
    text: Value,
}

impl Verdict {
    async fn of(near: &Live<'_>, owner: Option<&Live<'_>>) -> Done<Option<Self>> {
        let decide = near.other(DECIDE_ALONE);
        let Some(verdict) = decide.make("", (made(HOME, &NONE), owner)).await? else {
            return Ok(None);
        };
        let [result, text] = attributes(&verdict, ["outcome", "message"]).await?;
        Ok(Some(Self { result, text }))
    }

    async fn is(&self, near: &Live<'_>, name: &str) -> Done<bool> {
        let name = near.other(&format!("gateway.host_attach:{name}"));
        Ok(self.result == name.field::<Value>("").await?)
    }
}

/// How the question for the lock of the computer ended.
enum Lock {
    Ours,
    Unusable,
    Theirs,
}

/// Asks for the lock of the computer. The record gets the profiles later, when the gateway knows them.
async fn lock(near: &Live<'_>) -> Done<Lock> {
    let host = |name: &str| near.other(&format!("gateway.host_rendezvous:{name}"));
    let role = Object::name(ROLE);
    let found = host("claim_host_lock").part_of("", [&role]).await?;
    let result = must(found.item(0).await?)?;
    let is = async |name: &str| {
        let known = host(&format!("HostLockOutcome.{name}")).part("").await?;
        result.same(&known).await
    };
    if is("ACQUIRED").await? {
        let home = made("builtins:str", &[made(HOME, &NONE)]);
        let nobody: [Value; 0] = [];
        let named = json!({"profiles": Tuple { items: nobody.to_vec() }, "home": home});
        let publish = host("publish_record");
        publish.call_named::<Value>("", [&role], named).await?;
        tell(&host("cleanup_on_exit"), "", [&role]).await?;
        return Ok(Lock::Ours);
    }
    if is("COULD_NOT_OPEN").await? {
        let error: Value = found.call("__getitem__", [1]).await?;
        tracing::warn!(
            "Host gateway lock could not be opened ({}); this gateway is not discoverable. No second gateway is \
             implied — the lock directory itself is unusable.",
            str_of(&error)
        );
        return Ok(Lock::Unusable);
    }
    Ok(Lock::Theirs)
}

/// Makes this program the one gateway of the computer, or ends it when another one is there. Two programs can start at
/// the same moment, and only the lock decides then.
async fn claim(near: &Live<'_>, is_forced: bool) -> Done<()> {
    if !is_forced
        && let Some(verdict) = Verdict::of(near, None).await?
        && verdict.is(near, "REFUSE").await?
    {
        return Err(refused(near, verdict.text).await?);
    }
    match or_log(lock(near).await, "host gateway rendezvous failed")? {
        Some(Lock::Theirs) => {}
        _ => return Ok(()),
    }
    // The other program writes its record a moment later. Without it only the name is missing.
    let read = near.other("gateway.host_rendezvous:read_record");
    let named = json!({"include_stale": true});
    let owner = read.make_named("", [Object::name(ROLE)], named).await;
    let owner = or_log(owner, "host gateway record unreadable")?.flatten();
    let describe = async |unknown: &str| match &owner {
        Some(owner) => near.function::<String>(DESCRIBE, [owner]).await,
        None => Ok(unknown.to_owned()),
    };
    if is_forced {
        tracing::warn!(
            "--force: starting a second gateway although {} owns this host.",
            describe("another process").await?
        );
        return Ok(());
    }
    let home = || made(HOME, &NONE);
    if let Some(owner) = &owner {
        let is_other = "gateway.host_attach:launched_by_other_tenant";
        let place = owner.field::<Value>("home").await?;
        if near.function(is_other, (place, home())).await? {
            tracing::warn!(
                "Another Hermes home's gateway owns this host ({}); starting this home's gateway beside it.",
                describe("").await?
            );
            return Ok(());
        }
    }
    let is_alone = "hermes_cli.profiles:profile_is_standalone";
    if near.function(is_alone, [home()]).await? {
        // The list of profiles can be old now, so this looks again.
        let wait = Object::name("gateway.host_attach:ATTACH_CHANNEL_WAIT_S");
        let find = near.other(OWNER);
        let live = find
            .make_named("", (), json!({"wait_for_channel": wait}))
            .await?;
        if let Some(verdict) = Verdict::of(near, live.as_ref()).await? {
            return if verdict.is(near, "START").await? {
                Ok(())
            } else {
                Err(refused(near, verdict.text).await?)
            };
        }
    }
    if near
        .function("gateway.run:_owner_is_standalone", ())
        .await?
    {
        // The owner never serves this profile, and a second try would find the same owner.
        let command: String = near.function(MIGRATE, ()).await?;
        tracing::warn!(
            "Another profile's standalone gateway owns this host ({}); starting beside it rather than retrying a race \
             no second profile can win. Fold every profile onto one gateway with: {command}",
            describe("owner unknown").await?
        );
        return Ok(());
    }
    let refuse = near.other("gateway.run:_refuse_second_host_gateway");
    tell(&refuse, "", [json!(owner)]).await
}

/// Whether the gateway of the computer serves only its own profile.
async fn is_alone(near: &Live<'_>) -> Done<bool> {
    let Some(owner) = near.make("", ()).await? else {
        return Ok(false);
    };
    let own: Value = near.function("gateway.run:os.getpid", ()).await?;
    if owner.field::<Value>("pid").await? == own {
        return Ok(false);
    }
    let ask = near.other("gateway.host_attach:request_serve_profile");
    let name = made(NAME_OF, &[made(HOME, &NONE)]);
    match ask.make_named("", [name], json!({"owner": owner})).await? {
        Some(answer) => answer.is_on("standalone").await,
        None => Ok(false),
    }
}

/// Names the profiles that this gateway does not serve, because they want one of their own.
async fn log_alone(run: &Live<'_>) -> Done<()> {
    if !run.is_on("config.multiplex_profiles").await? {
        return Ok(());
    }
    let served = run.part_of("served_profile_names", ()).await?;
    let served: Vec<String> = run.function("builtins:list", [served]).await?;
    let find = run.other("hermes_cli.profiles:profiles_to_serve");
    let named = json!({"include_standalone": true, "include_parked": true});
    let all: Vec<Tuple<(String, Value)>> = find.call_named("", [true], named).await?;
    for Tuple {
        items: (name, home),
    } in all
    {
        let is_alone = "hermes_cli.profiles:profile_is_standalone";
        if name != "default" && !served.contains(&name) && run.function(is_alone, [home]).await? {
            let more = "hermes_cli.gateway_multiplex_mode:STANDALONE_DEPRECATION_NOTICE";
            let more: Value = run.other(more).field("").await?;
            tracing::warn!(
                "profile '{name}' is standalone (gateway.standalone: true); not served by this gateway. {}",
                str_of(&more)
            );
        }
    }
    Ok(())
}

/// Writes the profiles of this gateway into the record of the computer.
async fn publish(run: &Live<'_>) -> Done<()> {
    let host = |name: &str| run.other(&format!("gateway.host_rendezvous:{name}"));
    let role = Object::name(ROLE);
    if !host("owns_host_lock").says("", [&role]).await? {
        return Ok(());
    }
    let home: Value = run.function(HOME, ()).await?;
    let served = if run.is_on("config.multiplex_profiles").await? {
        let served = made("operator:methodcaller", &["served_profile_names"]);
        made("builtins:tuple", &[made("operator:call", &(served, run))])
    } else {
        json!(Tuple {
            items: [made(NAME_OF, &[&home])]
        })
    };
    let named = json!({"profiles": served, "home": made("builtins:str", &[home])});
    host("publish_record")
        .call_named::<Value>("", [role], named)
        .await
        .map(drop)
}

/// Uses the gateway that already works on this computer. `None` starts a new one, and `false` means that none may
/// start.
async fn attach(decide: &Live<'_>, replace: Value) -> Done<Option<bool>> {
    let named = json!({"replace": replace});
    let verdict = decide.part_of_named("", [made(HOME, &NONE)], named).await?;
    let [result, text] = attributes(&verdict, ["outcome", "message"]).await?;
    let is = async |name: &str| -> Done<bool> {
        let name = decide.other(&format!("gateway.host_attach:{name}"));
        Ok(result == name.field::<Value>("").await?)
    };
    let owner = verdict.child("owner").await?;
    let describe = async || match &owner {
        Some(owner) => owner.call::<String>("describe", ()).await,
        None => Ok("unknown".into()),
    };
    if is("ATTACH").await? {
        let owner = describe().await?;
        tracing::info!("Attaching to the host gateway instead of starting a second one: {owner}");
        decide.function::<Value>("builtins:print", [text]).await?;
        return Ok(Some(true));
    }
    if is("REFUSE").await? {
        let owner = describe().await?;
        tracing::error!("Refusing to start a second gateway on this host: {owner}");
        decide.function::<Value>("builtins:print", [text]).await?;
        return Ok(Some(false));
    }
    if is("REPLACE_HOST").await?
        && let Some(owner) = &owner
    {
        let end = decide.other("gateway.run:_start_gateway_replace_existing_instance");
        let pid: Value = owner.field("pid").await?;
        if !end.says("", (pid, true)).await? {
            return Ok(Some(false));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_last_value_of_a_flag() {
        let words = ["hermes", "--profile", "a", "--profile=tim", "-p"].map(str::to_owned);
        assert_eq!(flag_in(&words, "--profile"), Some("tim"));
        assert_eq!(flag_in(&words, "-p"), None);
        assert_eq!(flag_in(&words, "--prof"), None);
    }
}
