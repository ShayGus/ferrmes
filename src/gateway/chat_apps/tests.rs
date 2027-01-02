//! ferrmes against the saved answers of Hermes v1.0.8 in `tests/gateway/hermes/telegram_access.json`, and for the other
//! chat apps in `whatsapp_access.json`, `whatsapp_cloud_access.json`, `email_access.json` and `sms_access.json` beside it.
//! `test-kit/telegram_access_oracle.py` makes them. The task asked for the same start gate, settings, access checks, pairing
//! store, session key and session context as Hermes.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, Weak, mpsc},
    thread,
    time::Duration,
};

use ferrmes_approval::{GatewayApprovalRequest, SlashAccessPolicy};
use ferrmes_channels::{
    Attachment, ChatKind, FileCache, MessageEvent, MessageKind, Platform, RawMessage, RelaySource,
    RepliedMessage, SessionSource, Streaming, TextUnit, env_values,
};
use ferrmes_plugins::PluginCommand;
use ferrmes_prompt::settings_file::Leaf;
use ferrmes_redact::{KnownSecrets, Redactor};
use ferrmes_tools::{ToolContext, display::build_tool_preview};
use ferrmes_types::{
    AssistantMessage, Json, MessageDetails, MessageId, MessageLinks, StoredMessage, Timestamp,
    UserMessage,
};
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};
use tempfile::TempDir;

use super::{
    access::Access,
    app::App,
    approvals::{Shown, question, short_question},
    bot_loops::{BotLoopGuard, BotLoopSettings, Chain, Count, TurnEnd},
    commands::{Busy, BusyMode},
    config::{AppProfile, HomeChannel, ProfileError, StartGate, Warned},
    confirm::Said,
    connection::Connection,
    display::{Display, Heartbeat, LiveStatus, Switch, Thoughts},
    email::Email,
    live::LiveProfile,
    message::{for_model, reply_pointer, shown_name, voice_clips},
    origin::with_origin,
    pairing::{PairingStore, TEST_CLOCK},
    port::Port,
    progress::Style,
    registry::{self, Found, Line},
    relay::{Relay, app_of},
    saving::save,
    session_context::SessionContext,
    sms::Sms,
    strangers::Entry,
    telegram::{Telegram, observed::OVERHEARD, settings},
    variables::Variables,
    voices,
    whatsapp::WhatsApp,
    whatsapp_business::WhatsAppBusiness,
    wording::{FooterFacts, Hider, explain_nothing, footer_of, reasoning},
};
use crate::gateway::{
    agent::Notes,
    capture_logs,
    llm::Role,
    message_times::{Clock, without_times},
    plugins::live_settings,
    saved::Past,
    session::EndOfTurn,
};

pub(super) mod other_app;
mod routes;

mod brand {
    include!("../../../tests/common/mod.rs");
}

static SAVED: LazyLock<Value> = LazyLock::new(|| {
    let saved = include_str!("../../../tests/gateway/hermes/telegram_access.json");
    brand::apply_json(serde_json::from_str(saved).unwrap())
});
/// The answers for email, in the same form.
static SAVED_OF_EMAIL: LazyLock<Value> = LazyLock::new(|| {
    let saved = include_str!("../../../tests/gateway/hermes/email_access.json");
    brand::apply_json(serde_json::from_str(saved).unwrap())
});

/// The answers for SMS, in the same form.
static SAVED_OF_SMS: LazyLock<Value> = LazyLock::new(|| {
    let saved = include_str!("../../../tests/gateway/hermes/sms_access.json");
    brand::apply_json(serde_json::from_str(saved).unwrap())
});

/// The answers for the apps behind a relay, in the same form.
static SAVED_OF_RELAY: LazyLock<Value> = LazyLock::new(|| {
    let saved = include_str!("../../../tests/gateway/hermes/relay_access.json");
    brand::apply_json(serde_json::from_str(saved).unwrap())
});

/// The answers for `WhatsApp`, in the same form.
static SAVED_OF_WHATSAPP: LazyLock<Value> = LazyLock::new(|| {
    let saved = include_str!("../../../tests/gateway/hermes/whatsapp_access.json");
    brand::apply_json(serde_json::from_str(saved).unwrap())
});

/// The answers for `WhatsApp` Business, in the same form.
static SAVED_OF_WHATSAPP_BUSINESS: LazyLock<Value> = LazyLock::new(|| {
    let saved = include_str!("../../../tests/gateway/hermes/whatsapp_cloud_access.json");
    brand::apply_json(serde_json::from_str(saved).unwrap())
});

/// Runs all cases of a part of the apps behind a relay.
pub(super) fn compare_behind_relay(part: &str, answer: impl Fn(&Value) -> Value) {
    compare_all(&SAVED_OF_RELAY[part], answer);
}

/// Runs all cases of a part of each app that has saved answers for it.
pub(super) fn compare_apps(part: &str, answer: impl Fn(&'static dyn App, &Value) -> Value) {
    let apps: [(&'static dyn App, &Value); 5] = [
        (&Telegram, &SAVED),
        (&WhatsApp, &SAVED_OF_WHATSAPP),
        (&WhatsAppBusiness, &SAVED_OF_WHATSAPP_BUSINESS),
        (&Email, &SAVED_OF_EMAIL),
        (&Sms, &SAVED_OF_SMS),
    ];
    for (app, saved) in apps {
        if let Some(cases) = saved.get(part) {
            compare_all(cases, |case| answer(app, case));
        }
    }
}

/// Runs all cases of a part, and names each one that differs.
pub(super) fn compare(part: &str, answer: impl Fn(&Value) -> Value) {
    compare_all(&SAVED[part], answer);
}

fn compare_all(cases: &Value, answer: impl Fn(&Value) -> Value) {
    let cases = cases.as_array().unwrap();
    let mut wrong = Vec::new();
    for case in cases {
        let (ours, expected) = (answer(case), &case["expected"]);
        if ours != *expected {
            wrong.push(format!(
                "{}\n  Hermes  {expected}\n  ferrmes {ours}",
                case["name"]
            ));
        }
    }
    assert_ne!(cases.len(), 0);
    assert!(
        wrong.is_empty(),
        "{} of {} differ:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}

pub(super) struct Home(TempDir);

impl Home {
    pub(super) fn of(case: &Value) -> Self {
        let home = Self(TempDir::new().unwrap());
        fs::create_dir(home.path()).unwrap();
        home.write(&case["files"]);
        // The gateway does this before it opens its log, so a mistake in the file is known when Telegram starts.
        live_settings().read_before_the_log(&home.path());
        home
    }

    pub(super) fn path(&self) -> PathBuf {
        self.0.path().join("home")
    }

    pub(super) fn write(&self, files: &Value) {
        for (name, text) in files.as_object().into_iter().flatten() {
            let path = self.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = text.as_str().unwrap();
            // A file that is not UTF-8 stands in the cases as hexadecimal digits.
            let bytes = text.strip_prefix("hex:").map_or_else(
                || text.into(),
                |digits| base16ct::lower::decode_vec(digits).unwrap(),
            );
            fs::write(path, bytes).unwrap();
        }
    }

    fn managed(&self) -> Option<PathBuf> {
        Some(self.path().join("managed")).filter(|folder| folder.is_dir())
    }

    pub(super) fn live(&self, case: &Value) -> Result<Arc<LiveProfile>, ProfileError> {
        self.live_of(&Telegram, case)
    }

    pub(super) fn live_of(
        &self,
        app: &'static dyn App,
        case: &Value,
    ) -> Result<Arc<LiveProfile>, ProfileError> {
        let process = self.process(case);
        LiveProfile::with(
            app,
            &self.path(),
            self.managed(),
            &process,
            Warned::default(),
        )
        .map(Arc::new)
    }

    /// The variables of the process. The home is in the folder of the person.
    fn process(&self, case: &Value) -> BTreeMap<String, String> {
        let mut process = text_map(&case["process"]);
        let folder = self.0.path().to_str().unwrap();
        process.insert("HOME".to_owned(), folder.to_owned());
        process
    }

    /// The text of this computer with the names of the saved answers.
    fn clean(&self, text: &str) -> String {
        let home = self.path();
        let text = text.replace(home.to_str().unwrap(), "HOME");
        let mut clean = text;
        for app in ["telegram", "whatsapp", "whatsapp_cloud", "email", "sms"] {
            let approve = format!("approve {app} ");
            let mut parts = clean.split(&approve);
            let mut text = parts.next().unwrap().to_owned();
            for part in parts {
                let (code, part) = if part.starts_with('<') {
                    ("", part)
                } else {
                    ("CODE", &part[8..])
                };
                text = format!("{text}{approve}{code}{part}");
            }
            clean = text;
        }
        match clean.split_once("pairing code: `") {
            Some((before, after)) => format!("{before}pairing code: `CODE{}", &after[8..]),
            None => clean,
        }
    }
}

fn text_map(value: &Value) -> BTreeMap<String, String> {
    let rows = value.as_object().into_iter().flatten();
    rows.map(|(name, value)| (name.clone(), value.as_str().unwrap().to_owned()))
        .collect()
}

/// The lines of the log as `LEVEL text`, without the module.
pub(super) fn log_lines(logged: &str) -> Value {
    let lines = logged.lines().filter_map(|line| {
        let line = line
            .split_once("  ")
            .or_else(|| line.split_once(' '))?
            .1
            .trim_start();
        let (level, rest) = line.split_once(' ')?;
        let level = if level == "WARN" { "WARNING" } else { level };
        ["INFO", "WARNING", "ERROR"]
            .contains(&level)
            .then_some(())?;
        Some(Value::from(format!("{level} {}", rest.split_once(": ")?.1)))
    });
    lines.collect()
}

fn source(case: &Value) -> SessionSource {
    source_of(Platform::Telegram, case)
}

pub(super) fn source_of(platform: Platform, case: &Value) -> SessionSource {
    let text = |name: &str| case[name].as_str().map(str::to_owned);
    let platform = case["platform"]
        .as_str()
        .map_or(platform, |name| Platform::from_name(name).unwrap());
    let mut source = SessionSource::new(platform, case["chat_id"].as_str().unwrap_or("100"));
    source.chat_kind = match case["chat_type"].as_str().unwrap() {
        "" => ChatKind::Ambiguous,
        "dm" => ChatKind::Direct,
        "group" => ChatKind::Group,
        "forum" => ChatKind::Forum,
        "channel" => ChatKind::Channel,
        "thread" => ChatKind::Thread,
        other => panic!("{other}"),
    };
    source.user_id = text("user_id");
    source.user_name = text("user_name");
    source.chat_name = text("chat_name");
    source.chat_topic = text("chat_topic");
    source.thread_id = text("thread_id");
    source.is_bot = case["is_bot"] == true;
    source.shared_session = case["shared_session"] == true;
    source.relay = (case["relay"] == true).then(|| RelaySource {
        chat_type: text("chat_type"),
        user_id_alt: text("user_id_alt"),
        chat_id_alt: text("chat_id_alt"),
        scope_id: text("scope_id"),
        parent_chat_id: text("parent_chat_id"),
        profile: text("profile"),
        prospective_thread_id: text("prospective_thread_id"),
        auto_thread_initial_name: text("auto_thread_initial_name"),
        auto_thread_created: case["auto_thread_created"] == true,
    });
    source
}

/// What Hermes says when the old `gateway.json` cannot be read has the words of its own JSON reader, and the same
/// holds for the last part of the text about a wrong `config.yaml`.
fn without_reader_words(logs: &Value) -> Value {
    let lines = logs.as_array().into_iter().flatten();
    lines
        .map(|line| {
            let line = line.as_str().unwrap();
            let end = ["Error: ", "gateway.json: "]
                .iter()
                .filter_map(|mark| line.find(mark))
                .min();
            Value::from(&line[..end.unwrap_or(line.len())])
        })
        .collect()
}

#[test]
fn a_file_of_variables_reads_as_on_hermes() {
    compare("variables", |case| {
        let home = Home::of(case);
        let process = text_map(&case["process"]);
        let managed = home.managed();
        let mut variables = Variables::start(&home.path(), managed.as_deref(), &process).unwrap();
        for step in case["steps"].as_array().into_iter().flatten() {
            home.write(&step["files"]);
            variables
                .read_files(&home.path(), managed.as_deref())
                .unwrap();
        }
        let mut all = variables.all().clone();
        all.retain(|name, _| name.starts_with("X_"));
        let mut answer = json!(all);
        if case["shows_file"] == true {
            let file = fs::read(home.path().join(".env")).unwrap();
            answer["file"] = base16ct::lower::encode_string(&file).into();
        }
        answer
    });
}

#[test]
fn a_profile_gives_the_same_settings_as_on_hermes() {
    compare_apps("profiles", |app, case| {
        let home = Home::of(case);
        let (loaded, logged) = capture_logs(|| home.live_of(app, case));
        let Ok(live) = loaded else {
            return json!({"error": "KeyError"});
        };
        let expected = &case["expected"];
        let now = live.now();
        let mut ours = now.profile.shown(app);
        let process = home.process(case);
        let before = Variables::start(&home.path(), home.managed().as_deref(), &process).unwrap();
        let is_new = |name: &str, value: &str| before.value(name) != Some(value);
        let set = now.variables().all().iter();
        ours["variables"] = set
            .filter(|(name, value)| is_new(name, value))
            .map(|(name, value)| (name.clone(), Value::from(value.as_str())))
            .collect();
        // The channel reads this list as JSON, so the spaces and escapes in it have no meaning.
        let name = &*app.variable("MENTION_PATTERNS");
        let read = |text: &Value| serde_json::from_str::<Value>(text.as_str()?).ok();
        let theirs = expected.pointer("/variables").and_then(|all| all.get(name));
        let patterns = ours["variables"].get_mut(name);
        if let (Some(patterns), Some(theirs)) = (patterns, theirs)
            && read(patterns) == read(theirs)
        {
            *patterns = theirs.clone();
        }
        // Hermes keeps a number as it is. Only its text can go to a chat.
        if expected["typing_status_text"] == 5 && ours["typing_status_text"] == "5" {
            ours["typing_status_text"] = 5.into();
        }
        // Hermes has no settings of Telegram at all if no file and no variable names it.
        if expected.get("enabled").is_none() {
            assert_eq!(ours["enabled"], false, "{}", case["name"]);
        }
        let kept = ours.as_object_mut().unwrap();
        kept.retain(|name, _| expected.get(name).is_some());
        let clean = log_lines(&home.clean(&logged));
        let is_same = without_reader_words(&clean) == without_reader_words(&expected["logs"]);
        kept.insert(
            "logs".to_owned(),
            if is_same {
                expected["logs"].clone()
            } else {
                clean
            },
        );
        ours
    });
}

#[test]
fn each_sender_gets_what_hermes_gives_them() {
    compare_apps("chats", |app, case| {
        let home = Home::of(case);
        let live = home.live_of(app, case).unwrap();
        let access = Access::new(Arc::clone(&live), Arc::default()).unwrap();
        for user in case["approved"].as_array().into_iter().flatten() {
            let user = user.as_str().unwrap();
            let code = access
                .pairing
                .generate_code(app.name(), user, "")
                .unwrap()
                .unwrap();
            let store = PairingStore::of_command(&home.path()).unwrap();
            store.approve_code(app.name(), &code).unwrap().unwrap();
        }
        let mut clock = 1000.;
        let (steps, logged) = capture_logs(|| {
            let steps = case["steps"].as_array().unwrap().iter().map(|step| {
                home.write(&step["files"]);
                if step["turn"] != false {
                    live.read_variables().unwrap();
                }
                clock += step["after"].as_f64().unwrap_or_default();
                access.bot_loops.set_clock(clock);
                let source = source_of(app.platform(), &step["source"]);
                let chat = source.chat_id.clone();
                let text = step["text"].as_str().unwrap_or("hello");
                let event = MessageEvent::new(source, text, MessageKind::Text, RawMessage::None);
                let entry = access.admit(&event);
                let sent = match &entry {
                    Entry::Admitted | Entry::Dropped => json!([]),
                    Entry::Answer(text) => json!([[chat, home.clean(text)]]),
                    Entry::TellOwner(channel, text) => {
                        json!([[channel.chat_id, home.clean(text)]])
                    }
                };
                let mut answer = json!({"admitted": entry == Entry::Admitted, "sent": sent});
                if step["shows_privacy"] == true {
                    answer["hides_ids"] = live.now().hides_ids().into();
                }
                answer
            });
            steps.collect::<Vec<_>>()
        });
        // Hermes shows the home as `~/home` here, since its test home is in the folder of the person.
        let short = |value: Value| -> Value {
            serde_json::from_str(&value.to_string().replace("HOME/", "~/home/")).unwrap()
        };
        let logs = log_lines(&home.clean(&logged));
        let mut logs = short(logs);
        let expected = &case["expected"]["logs"];
        if without_reader_words(&logs) == without_reader_words(expected)
            || is_about_reload(&logs, expected)
        {
            logs = expected.clone();
        }
        json!({
            "steps": short(steps.into()),
            "logs": logs,
            "env": fs::read_to_string(home.path().join(".env")).unwrap(),
        })
    });
}

/// The text about a changed file that is wrong ends with the words of the reader.
fn is_about_reload(ours: &Value, expected: &Value) -> bool {
    let cut = |logs: &Value| -> Vec<String> {
        let lines = logs
            .as_array()
            .into_iter()
            .flatten()
            .map(|line| line.as_str().unwrap());
        let end = "keeping the current allowlists";
        // `LiveSettings` gives this warning, and its tests compare the text.
        let lines = lines.filter(|line| !line.starts_with("WARNING Your settings file ("));
        lines
            .map(|line| {
                line.find(end)
                    .map_or(line, |at| &line[..at + end.len()])
                    .to_owned()
            })
            .collect()
    };
    cut(ours) == cut(expected)
}

#[test]
fn an_exchange_of_bots_ends_as_on_hermes() {
    compare("loops", |case| {
        let settings =
            BotLoopSettings::of(&json!({"gateway": {"bot_loop_guard": case["settings"]}}));
        let guard = BotLoopGuard::default();
        let steps = case["steps"].as_array().unwrap().iter().map(|step| {
            guard.set_clock(step["at"].as_f64().unwrap());
            let chat = step["chat"].as_str().unwrap_or("1");
            let sender = step["sender"].as_str().unwrap_or_default();
            match step["do"].as_str().unwrap() {
                "message" => {
                    let is_bot = step["bot"] != false;
                    let count = if is_bot {
                        guard.count(&settings, chat)
                    } else {
                        Count::Allowed
                    };
                    match count {
                        Count::Tripped => return json!([false, "tripped"]),
                        Count::CoolingDown => return json!([false, "cooldown"]),
                        Count::Allowed => {}
                    }
                    let text = step["text"].as_str().unwrap();
                    match guard.follow(&settings, chat, sender, text, is_bot) {
                        Chain::Goes => json!([true, ""]),
                        Chain::Ended(reason) => json!([false, reason]),
                    }
                }
                "blocked" => guard.is_blocked(&settings, chat).into(),
                "reply" => {
                    guard.note_reply(&settings, chat, sender);
                    Value::Null
                }
                "finished" => {
                    guard.settle(&settings, chat, &TurnEnd::Finished);
                    Value::Null
                }
                _ => {
                    let seconds = step["seconds"].as_f64().map(Duration::from_secs_f64);
                    let end = TurnEnd::Refused {
                        reason: "billing",
                        resets_in: seconds,
                    };
                    guard.settle(&settings, chat, &end);
                    Value::Null
                }
            }
        });
        steps.collect()
    });
}

/// `allow_admin_from` names a person by each of their ids.
#[test]
fn an_admin_runs_the_commands_that_hermes_runs() {
    compare_apps("admins", |app, case| {
        let home = Home::of(case);
        let live = home.live_of(app, case).unwrap();
        let steps = case["steps"].as_array().unwrap().iter().map(|step| {
            let source = source_of(app.platform(), &step["source"]);
            let policy = live.commands(source.chat_kind).unwrap();
            policy.can_run(
                source.user_id.as_deref().unwrap_or_default(),
                step["command"].as_str().unwrap(),
            )
        });
        steps.map(Value::from).collect()
    });
}

fn profile_with(extra: &Value, group: bool, thread: bool) -> AppProfile {
    let mut profile = AppProfile::default();
    profile.extra = extra.as_object().cloned().unwrap_or_default();
    profile.group_sessions_per_user = group;
    profile.thread_sessions_per_user = thread;
    profile
}

#[test]
fn a_message_goes_to_the_same_conversation_as_on_hermes() {
    let answer = |app: &'static dyn App, case: &Value| {
        let mut profile = profile_with(
            &case["extra"],
            case["group"] != false,
            case["thread"] == true,
        );
        let source = source_of(app.platform(), &case["source"]);
        let home = Home::of(case);
        if let Some(folder) = case["session_path"].as_str() {
            let folder = home.path().join(folder).to_str().unwrap().into();
            profile.extra.insert("session_path".to_owned(), folder);
            profile.enabled = true;
        }
        let people = app.people(&home.path(), &profile, None);
        let (key, logged) = capture_logs(|| {
            profile.session_key(&source, case["profile"].as_str(), people.as_ref(), || {
                case["topic_mode"] == true
            })
        });
        json!({"key": key, "text": profile.with_sender(&source, "hello"), "logs": log_lines(&logged)})
    };
    compare_apps("keys", answer);
    compare_behind_relay("keys", |case| {
        let platform = case["source"]["platform"].as_str().unwrap();
        answer(app_of(Platform::from_name(platform).unwrap()), case)
    });
}

/// What [`Moment::hides_ids`] says with `privacy.redact_pii` of the case.
fn hides_ids(case: &Value, source: &SessionSource) -> bool {
    case["hides_ids"] == true && app_of(source.platform).is_pii_safe()
}

#[test]
fn the_model_reads_the_same_text_about_the_chat_as_on_hermes() {
    let answer = |app: &'static dyn App, case: &Value| -> Value {
        let list = |name: &str| case[name].as_array().cloned().unwrap_or_default();
        let platform = |name: &Value| Platform::from_name(name.as_str().unwrap());
        // `local` is no chat app of ferrmes, and Hermes leaves it out of this list.
        let connected: Vec<_> = list("connected")
            .iter()
            .filter(|name| *name != "local")
            .filter_map(platform)
            .collect();
        let channels = list("home_channels").into_iter().map(|row| {
            let channel = HomeChannel {
                chat_id: row[1].as_str().unwrap().to_owned(),
                name: row[2].as_str().unwrap().to_owned(),
                thread_id: None,
            };
            (platform(&row[0]).unwrap(), channel)
        });
        let source = source_of(app.platform(), &case["source"]);
        let context = SessionContext {
            source: &source,
            is_shared: case["shared"] == true,
            connected: &connected,
            home_channels: &channels.collect::<Vec<_>>(),
            home: "~/home",
            hides_ids: hides_ids(case, &source),
        };
        context.prompt().into()
    };
    compare_apps("prompts", answer);
    compare_behind_relay("prompts", |case| answer(&Relay, case));
}

#[test]
fn a_text_that_joins_a_turn_says_where_it_is_from_as_on_hermes() {
    let answer = |case: &Value| -> Value {
        let profile = profile_with(&Value::Null, case["group"] != false, false);
        let text = case["text"].as_str().unwrap();
        let raw = RawMessage::None;
        let mut event = MessageEvent::new(source(&case["source"]), text, MessageKind::Text, raw);
        case["message_id"]
            .as_str()
            .unwrap_or_default()
            .clone_into(&mut event.message_id);
        event.source.message_id = case["source"]["message_id"].as_str().map(str::to_owned);
        let hides_ids = hides_ids(case, &event.source);
        with_origin(text, &event, &profile, hides_ids).into()
    };
    compare("origins", answer);
    compare_behind_relay("origins", answer);
}

/// The files of the store with their rights. The ids and hashes of requests are random, so those texts are null.
fn files_of(home: &Path, folder: &Path, files: &mut Map<String, Value>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_of(home, &path, files);
            continue;
        }
        let name = path
            .strip_prefix(home)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        if name != ".env" && !name.contains("pairing") {
            continue;
        }
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let is_random = name.contains("-pending") || name.contains(".lock");
        let text = (!is_random).then(|| fs::read_to_string(&path).unwrap());
        files.insert(name, json!([format!("0o{mode:o}"), text]));
    }
}

#[test]
fn the_pairing_store_gives_the_answers_and_files_of_hermes() {
    compare_apps("stores", |app, case| {
        let home = Home::of(case);
        let folder = home.path();
        let mut clock = 1_767_225_600.0;
        TEST_CLOCK.set(Some(clock));
        let store = PairingStore::open(&home.path(), move |name| {
            let values = env_values(&folder, &BTreeMap::new());
            values.unwrap().remove(name)
        })
        .unwrap();
        let mut codes = BTreeMap::new();
        let (steps, logged) = capture_logs(|| {
            let steps = case["steps"].as_array().unwrap().iter().map(|step| {
                clock += step["after"].as_f64().unwrap_or_default();
                TEST_CLOCK.set(Some(clock));
                let platform = step["platform"].as_str().unwrap_or(app.name());
                let user = step["user"].as_str().unwrap_or_default();
                match step["do"].as_str().unwrap() {
                    "write" => {
                        home.write(&step["files"]);
                        Value::Null
                    }
                    "generate" => {
                        let name = step["name"].as_str().unwrap_or_default();
                        let code = store.generate_code(platform, user, name).unwrap();
                        let has_code = code.is_some();
                        codes.insert(user.to_owned(), code.unwrap_or_default());
                        has_code.into()
                    }
                    "approve" => {
                        let given = step["code"].as_str().map(str::to_owned);
                        let mut code = given.unwrap_or_else(|| codes[user].clone());
                        if step["spaced"] == true {
                            code = format!(" {} {} ", code[..4].to_lowercase(), &code[4..]);
                        }
                        approved(store.approve_code(platform, &code).unwrap())
                    }
                    "approve_request" => {
                        let given = step["code"].as_str().map(str::to_owned);
                        let id = given.unwrap_or_else(|| {
                            let pending = store.list_pending().unwrap();
                            let ours = pending.into_iter().find(|request| request.user_id == user);
                            ours.unwrap().request_id
                        });
                        approved(store.approve_request(platform, &id).unwrap())
                    }
                    "revoke" => store.revoke(platform, user).unwrap().into(),
                    "is_approved" => store.is_approved(platform, user).into(),
                    "pending" => sorted(store.list_pending().unwrap().into_iter().map(|row| {
                        json!([row.platform, row.user_id, row.user_name, row.age_minutes])
                    })),
                    "approved" => sorted(
                        store
                            .list_approved()
                            .unwrap()
                            .into_iter()
                            .map(|row| json!([row.platform, row.user_id, row.user_name])),
                    ),
                    "clear" => store.clear_pending().unwrap().into(),
                    "locked" => store.lockout_seconds(platform).is_some().into(),
                    "limited" => store.is_rate_limited(platform, user).into(),
                    "decline" => {
                        store.record_decline(platform, user).unwrap();
                        Value::Null
                    }
                    "declined" => store.has_recent_decline(platform, user).into(),
                    other => panic!("{other}"),
                }
            });
            steps.collect::<Vec<_>>()
        });
        TEST_CLOCK.set(None);
        let mut files = Map::new();
        files_of(&home.path(), &home.path(), &mut files);
        // Both programs keep the names of one person in a set, so their order in these files has no meaning.
        let times = files.iter_mut().filter(|(name, _)| {
            name.ends_with("_rate_limits.json") || name.ends_with("_declined.json")
        });
        for (name, row) in times {
            let expected = &case["expected"]["files"][name][1];
            let read =
                |text: &Value| serde_json::from_str::<Value>(text.as_str().unwrap()).unwrap();
            if expected.is_string() && read(expected) == read(&row[1]) {
                row[1] = expected.clone();
            }
        }
        json!({"steps": steps, "files": files, "logs": log_lines(&home.clean(&logged))})
    });
}

fn approved(person: Option<super::pairing::Approved>) -> Value {
    person.map_or(
        Value::Null,
        |person| json!({"user_id": person.user_id, "user_name": person.user_name}),
    )
}

fn sorted(rows: impl Iterator<Item = Value>) -> Value {
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by_key(ToString::to_string);
    rows.into()
}

/// The person who asked for this work wants Telegram to start only when it is connected.
#[test]
fn only_a_connected_bot_starts() {
    let gate = |name: &str, sessions_only| {
        let cases = SAVED["profiles"].as_array().unwrap();
        let case = cases.iter().find(|case| case["name"] == name).unwrap();
        Home::of(case)
            .live(case)
            .unwrap()
            .profile()
            .start_gate(&Telegram, sessions_only)
    };
    assert_eq!(gate("nothing is configured", false), StartGate::Off);
    assert_eq!(
        gate("a token in the variables connects", false),
        StartGate::Start
    );
    assert_eq!(
        gate("a token in the variables connects", true),
        StartGate::Off
    );
    assert_eq!(
        gate("off in the file wins over the token", false),
        StartGate::Off
    );
    assert_eq!(gate("enabled without a token", false), StartGate::NoKey);
    assert_eq!(gate("a relay turns the bot off", false), StartGate::Off);
}

fn live_with(config: &str, env: &str) -> (Home, Arc<LiveProfile>) {
    let case = json!({"files": {"config.yaml": config, ".env": env}, "process": {}});
    let home = Home::of(&case);
    let live = home.live(&case).unwrap();
    (home, live)
}

/// What a saved message knows of the account: Hermes takes the token from the settings when the channel has none. The
/// number is the one of `_adapter_credential_fingerprint`.
#[test]
fn a_saved_message_knows_the_token_of_the_settings() {
    let variables = "TWILIO_ACCOUNT_SID=AC0\nTWILIO_AUTH_TOKEN=made-up\n";
    for (config, connector) in [
        ("platforms: {sms: {token: synthetic}}\n", "68f89ec29bb00c93"),
        ("platforms: {sms: {token: ' '}}\n", "adapter:sms:"),
        ("sms: {token: synthetic}\n", "adapter:sms:"),
    ] {
        let case = json!({"files": {"config.yaml": config, ".env": variables}, "process": {}});
        let home = Home::of(&case);
        let live = home.live_of(&Sms, &case).unwrap();
        let gateway = Arc::new(Port::new(1, Weak::new(), Weak::new()));
        let files = FileCache::new(home.path(), None, None);
        let channel = Sms.channel(&live, gateway, files).unwrap();
        let connection = Connection::new(channel, live.profile().token.as_deref());
        assert_eq!(connection.connector, connector, "{config}");
    }
}

/// The task asked that a message during a turn does the same as in Hermes: the start reads what it does, and `/busy`
/// changes it, but not always for a text.
#[test]
fn a_message_during_a_turn_does_the_same_as_in_hermes() {
    compare("busy_modes", |case| {
        let home = Home::of(case);
        let told = |live: &LiveProfile| {
            let now = live.now();
            let [of_all, of_text] = now.busy.names();
            json!([of_all, of_text, Busy::is_told(&now)])
        };
        let live = home.live(case).unwrap();
        let mut answer = vec![told(&live)];
        for step in case["steps"].as_array().unwrap() {
            if step == "turn" {
                live.read_variables().unwrap();
            } else {
                let mut modes = BusyMode::ALL.into_iter();
                let mode = modes.find(|mode| step == mode.name()).unwrap();
                live.prepare_for_busy().unwrap();
                let change = (vec!["display", "busy_input_mode"], Leaf::Text(mode.name()));
                save(&home.path(), &[change]).unwrap();
                live.set_busy_mode(mode);
            }
            answer.push(told(&live));
        }
        answer.push(told(&home.live(case).unwrap()));
        answer.into()
    });
}

/// The task asked that a changed list of the profile reaches the running bot, as `_reload_config_gates` of Hermes does.
#[test]
fn a_running_bot_takes_a_changed_list_one_time() {
    let list = |users: &str| {
        format!(
            "group_sessions_per_user: false\ntelegram:\n  allow_from: [{users}]\n  reply_to_mode: all\n"
        )
    };
    let (home, live) = live_with(&list("1"), "TELEGRAM_BOT_TOKEN=12:synthetic\n");
    settings::of(&live);
    let seen = Mutex::new(live.profile());
    assert!(settings::newer(&live, &seen).is_none());
    home.write(&json!({"config.yaml": list("1, 22")}));
    assert!(settings::newer(&live, &seen).is_some());
    assert!(settings::newer(&live, &seen).is_none());

    let profile = live.profile();
    let now = live.now();
    let variable = |name| settings::bot_variable(&now, name);
    assert_eq!(profile.bot_extra("allow_from"), Some(json!([1, 22])));
    assert_eq!(
        variable("TELEGRAM_BOT_TOKEN").as_deref(),
        Some("12:synthetic")
    );
    assert_eq!(variable("TELEGRAM_REPLY_TO_MODE").as_deref(), Some("all"));
    assert_eq!(
        profile.bot_extra("group_sessions_per_user"),
        Some(json!(false))
    );
    assert_eq!(profile.bot_extra("typing_indicator"), Some(json!(true)));
}

#[test]
fn a_profile_loads_from_its_own_home() {
    let (home, _) = live_with("telegram:\n  allow_from: ['7']\n", "");
    let live = LiveProfile::load(&Telegram, &home.path(), Warned::default()).unwrap();
    assert_eq!(live.profile().extra["allow_from"], json!(["7"]));
}

/// `_is_callback_user_authorized` asks the same check as a message.
#[test]
fn a_button_takes_the_same_people_as_a_message() {
    let (_home, live) = live_with(
        "",
        "TELEGRAM_ALLOWED_USERS=7\nTELEGRAM_GROUP_ALLOWED_CHATS=-100\n",
    );
    let access = Access::new(live, Arc::default()).unwrap();
    let may = |user, kind, chat| access.may_press(user, kind, chat, false);
    assert!(may("7", ChatKind::Direct, "7"));
    assert!(!may("8", ChatKind::Direct, "8"));
    assert!(may("8", ChatKind::Group, "-100"));
    assert!(!may("8", ChatKind::Group, "-200"));
    assert!(!may("", ChatKind::Direct, "7"));
}

/// A list of chats closes the other groups also when all people may use the gateway (`_is_user_authorized`).
#[test]
fn a_list_of_groups_closes_the_other_groups() {
    let variables = "TELEGRAM_GROUP_ALLOWED_CHATS=-100\nGATEWAY_ALLOW_ALL_USERS=true\n";
    let (_home, live) = live_with("", variables);
    let access = Access::new(live, Arc::default()).unwrap();
    assert!(access.may_press("8", ChatKind::Direct, "8", false));
    assert!(access.may_press("8", ChatKind::Group, "-100", false));
    assert!(!access.may_press("8", ChatKind::Group, "-200", false));
}

/// `bridge_core_env_settings`: the same setting outside of all platforms counts only without one for the platform.
#[test]
fn a_setting_of_the_platform_wins_over_the_one_of_all() {
    let config = "require_mention: true\nplatforms:\n  telegram:\n    require_mention: false\n";
    let (_home, live) = live_with(config, "");
    let variable = settings::bot_variable(&live.now(), "TELEGRAM_REQUIRE_MENTION");
    assert_eq!(variable.as_deref(), Some("false"));
}

/// The cases of `test_slash_access.py`, through the settings of the profile.
#[test]
fn the_lists_of_admins_count_for_their_kind_of_chat() {
    let config = "telegram:\n  allow_admin_from: [1]\n  user_allowed_commands: [/Status]\n  group_allow_admin_from: ['2']\n";
    let (_home, live) = live_with(config, "TELEGRAM_BOT_TOKEN=12:synthetic\n");
    let may = |kind, user, command| live.commands(kind).unwrap().can_run(user, command);
    assert!(may(ChatKind::Direct, "1", "model"));
    assert!(!may(ChatKind::Direct, "2", "model"));
    assert!(may(ChatKind::Direct, "2", "status"));
    assert!(may(ChatKind::Group, "2", "model"));
    assert!(!may(ChatKind::Group, "1", "model"));
    let (_home, live) = live_with("", "");
    let open = live.commands(ChatKind::Direct).unwrap();
    assert!(open.can_run("anyone", "model"));
}

/// `_settle_bot_loop_guard` leaves the hold alone when a turn ends in another way than these two.
#[test]
fn a_stopped_turn_changes_no_hold() {
    let (settings, guard) = (BotLoopSettings::of(&json!({})), BotLoopGuard::default());
    guard.set_clock(1000.);
    let refused = TurnEnd::Refused {
        reason: "billing",
        resets_in: None,
    };
    guard.settle(&settings, "1", &refused);
    guard.settle(&settings, "1", &TurnEnd::Other);
    let next = guard.follow(&settings, "1", "9", "hello", true);
    assert!(!matches!(next, Chain::Goes));
    guard.settle(&settings, "1", &TurnEnd::Finished);
    assert!(matches!(
        guard.follow(&settings, "1", "9", "hello", true),
        Chain::Goes
    ));
}

fn store_in(home: &Path) -> PairingStore {
    PairingStore::open(home, |_| None).unwrap()
}

fn approve(store: &PairingStore, user: &str) {
    let code = store.generate_code("telegram", user, "").unwrap().unwrap();
    store.approve_code("telegram", &code).unwrap().unwrap();
}

/// `TestProfileScopedStorage` of Hermes.
#[test]
fn each_profile_has_its_own_store() {
    let home = TempDir::new().unwrap();
    let root = home.path();
    let of = |name: &str| PairingStore::of_profile(root, name, |_| None);
    for name in ["../escape", "a/b", "..", "x/../../escape"] {
        assert!(of(name).is_err(), "{name}");
    }
    assert!(!root.join("profiles").exists());
    approve(&of("Work").unwrap(), "1");
    assert!(
        root.join("profiles/work/platforms/pairing/telegram-approved.json")
            .is_file()
    );
    assert!(of("work").unwrap().is_approved("telegram", "1"));
    let global = of("default").unwrap();
    assert!(!global.is_approved("telegram", "1"));
    approve(&global, "2");
    assert!(store_in(root).is_approved("telegram", "2"));
    assert!(!of("work").unwrap().is_approved("telegram", "2"));
}

/// `test_revoke_from_other_store_is_not_undone_by_inflight_approval`: here another program holds the lock and adds a
/// person while a second one takes the approval of somebody away.
#[test]
fn two_programs_do_not_undo_the_work_of_each_other() {
    let home = TempDir::new().unwrap();
    let store = store_in(home.path());
    approve(&store, "carol");
    let folder = home.path().join("platforms/pairing");
    let path = folder.join("telegram-approved.json");
    let lock = fs::File::options()
        .append(true)
        .open(folder.join(".lock"))
        .unwrap();
    lock.lock().unwrap();
    let before = fs::read_to_string(&path).unwrap();
    let (sender, done) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| {
            sender
                .send(store_in(home.path()).revoke("telegram", "carol").unwrap())
                .unwrap();
        });
        let early = done.recv_timeout(Duration::from_millis(300));
        assert!(early.is_err(), "the revoke did not wait for the lock");
        fs::write(
            &path,
            before.replacen('{', r#"{"alice": {"user_name": "Alice"},"#, 1),
        )
        .unwrap();
        lock.unlock().unwrap();
        assert!(done.recv().unwrap());
    });
    assert!(store.is_approved("telegram", "alice"));
    assert!(!store.is_approved("telegram", "carol"));
}

/// `test_failed_pending_write_leaves_revoke_retryable`.
#[test]
fn a_revoke_that_fails_can_run_again() {
    let home = TempDir::new().unwrap();
    let store = store_in(home.path());
    approve(&store, "1");
    let pending = home.path().join("platforms/pairing/telegram-pending.json");
    fs::remove_file(&pending).unwrap();
    // No file can take the place of a folder that has something in it.
    fs::create_dir_all(pending.join("full")).unwrap();
    assert!(store.revoke("telegram", "1").is_err());
    assert!(store.is_approved("telegram", "1"));
    fs::remove_dir_all(&pending).unwrap();
    assert!(store.revoke("telegram", "1").unwrap());
    assert!(!store.is_approved("telegram", "1"));
}

/// `test_unreadable_pending_file_still_revokes_and_kills_stale_codes`.
#[test]
fn a_revoke_ends_codes_that_it_cannot_read() {
    let home = TempDir::new().unwrap();
    let store = store_in(home.path());
    approve(&store, "1");
    TEST_CLOCK.set(Some(4_000_000_000.));
    let code = store.generate_code("telegram", "1", "").unwrap().unwrap();
    let pending = home.path().join("platforms/pairing/telegram-pending.json");
    fs::set_permissions(&pending, fs::Permissions::from_mode(0o000)).unwrap();
    assert!(store.revoke("telegram", "1").unwrap());
    fs::set_permissions(&pending, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(store.approve_code("telegram", &code).unwrap().is_none());
    TEST_CLOCK.set(None);
    assert!(!store.is_approved("telegram", "1"));
}

/// `test_approval_cache_reuses_parse_and_observes_replacement` and `..._unreadable_files_fail_closed`.
#[test]
fn an_approval_ends_when_its_file_changes_or_closes() {
    let home = TempDir::new().unwrap();
    let store = store_in(home.path());
    let path = home.path().join("platforms/pairing/telegram-approved.json");
    // Hermes reads it as `utf-8-sig`.
    fs::write(&path, "\u{feff}{\"user1\": {}}").unwrap();
    assert!(store.is_approved("telegram", "user1"));
    let time = fs::metadata(&path).unwrap().modified().unwrap();
    let other = home.path().join("other");
    fs::write(&other, r#"{"user2": {}}"#).unwrap();
    fs::File::options()
        .append(true)
        .open(&other)
        .unwrap()
        .set_modified(time)
        .unwrap();
    fs::rename(&other, &path).unwrap();
    assert!(!store.is_approved("telegram", "user1"));
    assert!(store.is_approved("telegram", "user2"));

    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let (is_approved, logged) = capture_logs(|| store.is_approved("telegram", "user2"));
    assert!(!is_approved);
    assert!(
        logged.contains("exists but is not readable as uid="),
        "{logged}"
    );
    fs::remove_file(&path).unwrap();
    assert!(!store.is_approved("telegram", "user2"));
}

/// The settings of `display`, as the chat gets them.
#[test]
fn the_chat_shows_what_hermes_shows() {
    let answer = |app: &'static dyn App, case: &Value| {
        let display = Display::new(json!({"display": case["display"]}), app);
        let (mode, logged) = capture_logs(|| display.tool_mode(case["mode"].as_str()));
        let heartbeat = match display.heartbeat() {
            Heartbeat::Off => json!(false),
            Heartbeat::Exact => json!(true),
            Heartbeat::General => json!("generic"),
        };
        let thoughts = match display.thoughts() {
            Thoughts::Code => "code",
            Thoughts::Quote => "blockquote",
            Thoughts::Small => "subtext",
        };
        let grouping = if display.separates_tools() {
            "separate"
        } else {
            "accumulate"
        };
        let mut answer = json!({
            "tool_progress": display.tool_mode(None).name(),
            "tool_progress_grouping": grouping,
            "reasoning_style": thoughts,
            "tool_preview_length": display.preview_length(),
            "long_running_notifications": heartbeat,
            "mode": mode.name(),
            "footer": display.footer(),
            "logs": log_lines(&logged),
        });
        for switch in [
            Switch::ShowsReasoning,
            Switch::ShowsComments,
            Switch::ShowsThoughts,
            Switch::HidesWarnings,
            Switch::ShowsBusyDetail,
            Switch::SaysThatItSteered,
            Switch::CleansUp,
            Switch::HasFriendlyLabels,
        ] {
            answer[switch.name()] = display.is_on(switch).into();
        }
        answer
    };
    compare_apps("displays", answer);
    compare_behind_relay("displays", |case| {
        let app = app_of(Platform::from_name(case["platform"].as_str().unwrap()).unwrap());
        let (live_status, logged) =
            capture_logs(|| Display::new(json!({"display": case["display"]}), app).live_status());
        let mut answer = answer(app, case);
        answer["live_status"] = match live_status {
            LiveStatus::Off => "off",
            LiveStatus::Verb => "verb",
            LiveStatus::Full => "full",
        }
        .into();
        answer["logs"]
            .as_array_mut()
            .unwrap()
            .extend(log_lines(&logged).as_array().unwrap().clone());
        answer
    });
}

#[test]
fn an_answered_text_reaches_the_model_as_on_hermes() {
    compare("quotes", |case| {
        reply_pointer(case["text"].as_str().unwrap(), case["own"] == true).into()
    });
}

#[test]
fn a_file_has_the_same_name_as_on_hermes() {
    let answer = |case: &Value| -> Value {
        let path = Path::new(case["path"].as_str().unwrap());
        shown_name(path, case["original"].as_str()).into()
    };
    compare("names", answer);
    compare_behind_relay("names", answer);
}

#[test]
fn a_time_before_a_text_goes_as_on_hermes() {
    compare("times", |case| {
        without_times(case["text"].as_str().unwrap()).into()
    });
}

/// `gateway.message_timestamps`: the time stands before the new message and before the ones in the chat.
#[test]
fn the_times_of_the_messages_reach_the_model_as_on_hermes() {
    compare("clocks", |case| {
        let zone = || TimeZone::get(text_of(case, "zone")).unwrap();
        let clock = Clock::of(&case["settings"], zone);
        let time = |time: &Value| time.as_f64().map(Timestamp::from_secs_f64);
        let chat = case["chat"].as_array().into_iter().flatten().zip(1..);
        let chat = chat.map(|(row, id)| {
            let text = text_of(row, "content");
            let body = if row["role"] == "assistant" {
                AssistantMessage::new(text).into()
            } else {
                UserMessage::new(text).into()
            };
            let metadata = Json::from(row["display_metadata"].clone());
            StoredMessage {
                id: MessageId::new(id).into(),
                body,
                timestamp: time(&row["timestamp"]),
                uid: None,
                details: MessageDetails {
                    api_content: row["api_content"].as_str().map(str::to_owned),
                    compressed_summary: row["_compressed_summary"] == true,
                    display_metadata: metadata.to_object().unwrap_or_default(),
                    ..MessageDetails::default()
                },
                links: MessageLinks::default(),
                unusual: BTreeMap::new(),
            }
        });
        let now = Timestamp::from_secs_f64(1_800_000_000.0);
        let past = Past::new(chat.collect(), now, false, clock.as_ref());
        let history = past.messages.iter();
        let history = history.map(|message| json!([&*message.stored, &*message.content]));
        let message = &case["message"];
        let text = message[0].as_str().unwrap_or_default();
        let stamped = clock
            .as_ref()
            .map(|clock| clock.stamp(text, time(&message[1])));
        json!({
            "is_on": clock.is_some(),
            "history": history.collect::<Vec<_>>(),
            "message": stamped.unwrap_or_else(|| text.to_owned()),
        })
    });
}

/// `stt.enabled: false`: the model reads where the clip is and how long it is.
#[test]
fn a_voice_message_that_stays_sound_reads_as_on_hermes() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    compare("voices", |case| {
        let home = Home::of(case);
        let clips = case["clips"].as_array().unwrap().iter();
        let clips = clips.map(|clip| home.path().join(clip.as_str().unwrap()));
        let note = runtime.block_on(voices::note(clips.collect(), false));
        home.clean(&note.unwrap_or_default()).into()
    });
}

/// A message that the bot only overheard is no question of the past.
#[test]
fn the_overheard_messages_stand_where_hermes_puts_them() {
    compare("contexts", |case| {
        let chat = case["chat"].as_array().unwrap().iter().zip(1..);
        let chat = chat.map(|(row, id)| {
            let text = row[2].as_str().unwrap();
            let body = if row[0] == "user" {
                UserMessage::new(text).into()
            } else {
                AssistantMessage::new(text).into()
            };
            StoredMessage {
                id: MessageId::new(id).into(),
                body,
                timestamp: Some(Timestamp::from_secs_f64(1.5)),
                uid: None,
                details: MessageDetails {
                    observed: row[1] == "overheard",
                    ..MessageDetails::default()
                },
                links: MessageLinks::default(),
                unusual: BTreeMap::new(),
            }
        });
        let separates = case["prompt"]
            .as_str()
            .is_some_and(|text| text.contains(OVERHEARD));
        let past = Past::new(
            chat.collect(),
            Timestamp::from_secs_f64(2.5),
            separates,
            None,
        );
        let history = past.messages.iter().map(|message| {
            let role = if message.role == Role::User {
                "user"
            } else {
                "assistant"
            };
            json!([role, &*message.content])
        });
        let text = case["text"].as_str().unwrap();
        let notes = Notes::default().with_overheard(past.overheard);
        json!({
            "history": history.collect::<Vec<_>>(),
            "message": notes.around(text).unwrap_or_else(|| text.to_owned()),
        })
    });
}

/// A command changes one setting, and the comments of the person stay (`_save_gateway_config_key`).
#[test]
fn a_command_changes_one_setting_as_on_hermes() {
    compare("savings", |case| {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("config.yaml");
        if let Some(text) = case["config"].as_str() {
            fs::write(&file, text).unwrap();
        }
        let value = match &case["value"] {
            Value::Bool(is_on) => Leaf::Switch(*is_on),
            value => Leaf::Text(value.as_str().unwrap()),
        };
        let path = case["key"].as_str().unwrap().split('.').collect();
        let is_saved = save(home.path(), &[(path, value)]).is_ok();
        let text = fs::read_to_string(&file).unwrap();
        let comments = text
            .lines()
            .filter_map(|line| Some(&line[line.find('#')?..]));
        let comments: Vec<_> = comments.collect();
        let settings = ferrmes_yaml::safe_load(&text).unwrap().to_json();
        json!([is_saved, settings, comments])
    });
}

/// `/sethome` and `/model --global` of Hermes write no old key again: it goes with its value, and the others and their comments stay.
#[test]
fn a_command_takes_a_setting_away() {
    for (before, path, after) in [
        (
            "model:\n  # mine\n  default: a\n  size: 7 # old\n  key: b\nend: 1\n",
            &["model", "size"][..],
            "model:\n  # mine\n  default: a\n  key: b\nend: 1\n",
        ),
        (
            "model:\n  default: a\n  list:\n    - 1\n    - 2\n",
            &["model", "list"],
            "model:\n  default: a\n",
        ),
        (
            "model: {size: 7, default: a} # all\n",
            &["model", "size"],
            // The comment stays in its column.
            "model: { default: a}         # all\n",
        ),
        (
            "model: {default: a, size: 7}\n",
            &["model", "size"],
            "model: {default: a}\n",
        ),
        (
            "model:\n  default: a\n",
            &["model", "size"],
            "model:\n  default: a\n",
        ),
    ] {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("config.yaml");
        fs::write(&file, before).unwrap();
        save(home.path(), &[(path.to_vec(), Leaf::Absent)]).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), after);
    }
}

fn text_of<'c>(case: &'c Value, name: &str) -> &'c str {
    case[name].as_str().unwrap_or_default()
}

/// The keys that a person may have in their own settings are not in these texts.
fn with_hider<T>(answer: impl FnOnce(&Hider<'_>) -> T) -> T {
    answer(&Hider {
        redactor: &Redactor::new(true),
        known: &KnownSecrets::default(),
        keeps_phone_numbers: false,
        keeps_all: false,
    })
}

#[test]
fn a_failure_of_the_model_server_reads_as_on_hermes() {
    compare("failures", |case| {
        with_hider(|hider| hider.clean(text_of(case, "text")).into())
    });
}

#[test]
fn the_same_lines_about_a_turn_stay_out_of_the_chat_as_on_hermes() {
    compare("statuses", |case| {
        with_hider(|hider| hider.status(text_of(case, "text")).into())
    });
}

#[test]
fn a_turn_without_an_answer_says_why_as_on_hermes() {
    compare("nothings", |case| {
        let end = &case["end"];
        let is = |name: &str| end[name] == true;
        let reasons = [
            "truncated",
            "session_persistence_failed:disk",
            "session_persistence_failed:locked",
            "context_overflow",
            "payload_too_large",
            "rate_limit",
            "format_error",
            "unknown",
        ];
        let end = EndOfTurn {
            response: String::new(),
            is_failed: is("failed"),
            is_interrupted: is("interrupted"),
            is_partial: is("partial"),
            has_run: true,
            is_exhausted: is("compression_exhausted"),
            calls: end["api_calls"].as_u64().unwrap(),
            error: end["error"].as_str().map(str::to_owned),
            failure_reason: reasons
                .into_iter()
                .find(|reason| end["failure_reason"] == *reason),
            is_unsaved_after_tools: is("tools_may_have_run"),
            notice: None,
            thoughts: None,
            model: None,
            served_model: None,
            context_tokens: 0,
            context_length: None,
            can_retry: false,
            resets_at: None,
            unheard: None,
            late: None,
            admission_settled: true,
            unsaved: None,
        };
        explain_nothing(&end, text_of(case, "response").to_owned()).into()
    });
}

#[test]
fn the_thoughts_of_the_model_look_as_on_hermes() {
    compare("thoughts", |case| {
        let settings = json!({"display": {"reasoning_style": case["style"]}});
        reasoning(text_of(case, "text"), &Display::new(settings, &Telegram)).into()
    });
}

#[test]
fn the_line_below_an_answer_is_the_one_of_hermes() {
    compare("footers", |case| {
        let facts = &case["facts"];
        let fields = case["fields"].as_array().unwrap().iter();
        let fields: Vec<_> = fields
            .map(|field| field.as_str().unwrap().to_owned())
            .collect();
        let facts = FooterFacts {
            model: facts["model"].as_str(),
            served_model: facts["served_model"].as_str(),
            context_tokens: facts["context_tokens"].as_u64().unwrap(),
            context_length: facts["context_length"].as_u64(),
            folder: facts["cwd"].as_str().map(Path::new),
            user_home: Some(Path::new("/home/ann")),
            turn: Duration::from_secs_f64(facts["turn_seconds"].as_f64().unwrap()),
        };
        footer_of(&facts, &fields).into()
    });
}

#[test]
fn a_call_of_a_tool_looks_as_on_hermes() {
    compare("tool_lines", |case| {
        let display = json!({
            "tool_progress": case["mode"].as_str().unwrap_or("all"),
            "tool_preview_length": case["length"].as_u64().unwrap_or(40),
            "friendly_tool_labels": case["friendly"] != false,
        });
        let style = Style::of(&Display::new(json!({"display": display}), &Telegram), None);
        let context = ToolContext::new("/work".into(), "/home".into());
        let mut was_command = false;
        let calls = case["calls"].as_array().unwrap().iter();
        calls
            .map(|call| {
                let (name, args) = (call[0].as_str().unwrap(), &call[1]);
                let preview = build_tool_preview(name, args.as_object().unwrap(), 0, &context)
                    .unwrap_or_default();
                Value::from(style.line(name, &preview, args, &mut was_command))
            })
            .collect()
    });
}

#[test]
fn the_same_words_answer_a_question_as_on_hermes() {
    compare("words", |case| {
        let said = Said::of_text(text_of(case, "text"));
        said.map(|said| match said {
            Said::Once => "once",
            Said::Always => "always",
            Said::Cancel => "cancel",
        })
        .into()
    });
}

fn request_of(case: &Value, command: String) -> (GatewayApprovalRequest, Shown) {
    let reason = text_of(case, "reason").to_owned();
    let request = GatewayApprovalRequest {
        request_id: "1".to_owned(),
        command: command.clone(),
        pattern_key: String::new(),
        pattern_keys: Vec::new(),
        description: reason.clone(),
        allow_permanent: case["allow_permanent"] != false,
        allow_session: case["allow_session"] != false,
        smart_denied: case["smart_denied"] == true,
        timeout_s: case["timeout"].as_u64().unwrap_or(300),
    };
    let shown = Shown {
        command,
        reason,
        timeout: request.timeout_s,
    };
    (request, shown)
}

#[test]
fn a_question_without_buttons_reads_as_on_hermes() {
    compare("approvals", |case| {
        let (request, shown) = request_of(case, text_of(case, "command").to_owned());
        question(&request, &shown).into()
    });
}

/// Nobody can say yes to a command of which they see only the start.
#[test]
fn a_question_that_is_too_long_reads_as_on_hermes() {
    compare("long_approvals", |case| {
        let times = usize::try_from(case["times"].as_u64().unwrap()).unwrap();
        let command = text_of(case, "start").to_owned() + &text_of(case, "command").repeat(times);
        let (request, shown) = request_of(case, command);
        let chat = Streaming {
            unit: TextUnit::Utf16,
            ..Streaming::default()
        };
        let (text, is_deny_only) = short_question(&request, &shown, &chat);
        json!([text, is_deny_only])
    });
}

/// `_handle_message_with_agent` of Hermes gives a steer that came too late to the model as it is: it already names its
/// sender and its place.
#[test]
fn a_text_that_a_turn_left_over_gets_no_second_name() {
    let profile = profile_with(&json!({}), false, false);
    let of = json!({"chat_type": "group", "chat_id": "-1", "user_id": "1", "user_name": "Ann", "shared_session": true});
    let of = source(&of);
    let text = "[Ann] Also the tests";
    let event = |raw| MessageEvent::new(of.clone(), text, MessageKind::Text, raw);
    assert_eq!(
        for_model(&event(RawMessage::None), &profile, "", None),
        text
    );
    let of_telegram = event(RawMessage::Json(Value::Null));
    assert_eq!(
        for_model(&of_telegram, &profile, "", None),
        format!("[Ann] {text}")
    );
}

/// `/help` and the menu name `/verbose` only where it works (`display.tool_progress_command`).
#[test]
fn a_command_that_is_off_stands_in_no_list() {
    let policy = SlashAccessPolicy::default();
    for has_verbose in [false, true] {
        let help = registry::help(Platform::Telegram, "", "1", &policy, has_verbose);
        let (menu, _) = registry::menu(&json!({}), 100, has_verbose, &[]);
        assert_eq!(help.contains("`/verbose"), has_verbose, "{help}");
        assert_eq!(menu.iter().any(|(name, _)| name == "verbose"), has_verbose);
        assert!(menu.iter().any(|(name, _)| name == "status"));
    }
}

/// A plugin can take no name of Hermes, also if ferrmes does not have the command yet (`resolve_command`).
#[test]
fn each_command_of_hermes_has_its_place() {
    compare("commands", |_| {
        let names: BTreeSet<_> = registry::taken().collect();
        let mut places = json!({"chats": [], "terminal": [], "retired": []});
        for name in names {
            let place = match Line::of_setting(name.to_owned(), "").find() {
                Found::Command(_) | Found::Missing(_) => "chats",
                Found::OnlyInTerminal(_) => "terminal",
                Found::Renamed(_) => "retired",
                Found::Unknown => "nowhere",
            };
            assert_eq!(registry::is_for_chats(name), place == "chats", "{name}");
            places[place].as_array_mut().unwrap().push(name.into());
        }
        places
    });
}

/// The menu has no commands that ferrmes does not have yet, and its texts are those of ferrmes.
#[test]
fn a_command_of_a_plugin_has_the_same_place_in_the_menu_as_on_hermes() {
    compare("menus", |case| {
        let commands: Vec<_> = case["commands"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, command)| PluginCommand {
                name: name.clone(),
                description: command["description"].as_str().map(str::to_owned),
                args_hint: text_of(command, "args_hint").to_owned(),
                runs_beside_turn: false,
            })
            .collect();
        let live = Home::of(case).live(case).unwrap();
        let extra = Value::Object(live.now().profile.extra.clone());
        let (menu, _) = registry::menu(&extra, 100, false, &commands);
        let mut menu = menu.into_iter().peekable();
        let wanted = case["expected"].as_array().unwrap().iter();
        let rows = wanted.filter_map(|row| {
            let name = row[0].as_str().unwrap();
            let found = Line::of_setting(name.to_owned(), "").find();
            if matches!(found, Found::Missing(_)) {
                return Some(row.clone());
            }
            let (ours, text) = menu.next()?;
            let is_own = matches!(found, Found::Command(_));
            let text = if is_own { row[1].clone() } else { text.into() };
            Some(json!([ours, text]))
        });
        let rows = rows.collect();
        assert_eq!(menu.next(), None);
        rows
    });
}

#[test]
fn the_model_reads_the_same_text_for_a_message_as_on_hermes() {
    let profile = profile_with(&json!({}), true, false);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    compare("messages", |case| {
        let given = &case["event"];
        let kinds = [
            MessageKind::Photo,
            MessageKind::Voice,
            MessageKind::Audio,
            MessageKind::Video,
            MessageKind::Document,
        ];
        let kind = kinds
            .into_iter()
            .find(|kind| given["type"] == kind.as_str());
        let mut event = MessageEvent::new(
            source(&given["source"]),
            text_of(given, "text"),
            kind.unwrap_or(MessageKind::Text),
            RawMessage::Json(Value::Null),
        );
        event.channel_context = given["channel_context"].as_str().map(str::to_owned);
        let paths = given["media_urls"].as_array().into_iter().flatten();
        event.attachments = paths
            .zip(0..)
            .map(|(path, place)| {
                let media_type = given["media_types"][place].as_str().unwrap();
                let mut file = Attachment::new(path.as_str().unwrap(), media_type);
                file.original_name = given["media_filenames"][place].as_str().map(str::to_owned);
                file
            })
            .collect();
        let inlined = given["media_text_inlined"].as_array().into_iter().flatten();
        event.media_text_inlined = inlined.map(Value::as_bool).collect();
        event.reply_to = given["reply_to_message_id"]
            .as_str()
            .map(|id| RepliedMessage {
                message_id: Some(id.to_owned()),
                text: given["reply_to_text"].as_str().map(str::to_owned),
                is_own: given["reply_to_is_own_message"] == true,
                ..RepliedMessage::default()
            });
        let clips = voice_clips(&event);
        let voices = runtime.block_on(voices::note(clips, true));
        for_model(&event, &profile, "", voices).into()
    });
}

#[test]
fn whatsapp_business_config_token_and_python_port_and_slash_gate_match_hermes() {
    // 1. `config.yaml` token/api_key connects WhatsApp Business, matching config_connected_extra.
    let home = Home::of(&json!({
        "files": {
            "config.yaml": "platforms:\n  whatsapp_cloud:\n    enabled: true\n    token: tok-1\n"
        }
    }));
    let live = home.live_of(&WhatsAppBusiness, &json!({})).unwrap();
    assert!(WhatsAppBusiness.can_connect(&live.profile()));

    // 2. Python int syntax (`8_090`) in WHATSAPP_CLOUD_WEBHOOK_PORT is parsed.
    let home = Home::of(&json!({
        "files": {
            ".env": "WHATSAPP_CLOUD_PHONE_NUMBER_ID=1000100\nWHATSAPP_CLOUD_ACCESS_TOKEN=tok\nWHATSAPP_CLOUD_WEBHOOK_PORT=8_090\n"
        }
    }));
    let live = home.live_of(&WhatsAppBusiness, &json!({})).unwrap();
    assert_eq!(live.profile().extra.get("webhook_port"), Some(&json!(8090)));

    // 3. `allow_admin_from` gates approval and slash-confirm answers on WhatsApp Business.
    let home = Home::of(&json!({
        "files": {
            "config.yaml": "platforms:\n  whatsapp_cloud:\n    enabled: true\n    allow_admin_from: ['111']\n",
            ".env": "WHATSAPP_CLOUD_PHONE_NUMBER_ID=1000100\nWHATSAPP_CLOUD_ACCESS_TOKEN=tok\nWHATSAPP_CLOUD_ALLOWED_USERS=111,222\n"
        }
    }));
    let live = home.live_of(&WhatsAppBusiness, &json!({})).unwrap();
    let policy = live.commands(ChatKind::Direct).unwrap();
    let authority = ferrmes_approval::PromptAuthority {
        requester_id: "111".to_owned(),
        requester_name: "Admin".to_owned(),
        chat_type: "dm".to_owned(),
        approvers: vec!["*".to_owned()],
        approvers_only: false,
    };
    let member = ferrmes_approval::Answerer {
        actor_id: "222",
        policy: ferrmes_approval::AnswerPolicy::Chat(&policy),
        admitted: true,
    };
    let admin = ferrmes_approval::Answerer {
        actor_id: "111",
        policy: ferrmes_approval::AnswerPolicy::Chat(&policy),
        admitted: true,
    };
    assert!(ferrmes_approval::answer_refusal(&authority, &member, "once").is_some());
    assert_eq!(
        ferrmes_approval::answer_refusal(&authority, &admin, "once"),
        None
    );
    assert!(ferrmes_approval::command_refusal(&authority, &member, "new").is_some());
    assert_eq!(
        ferrmes_approval::command_refusal(&authority, &admin, "new"),
        None
    );
}
