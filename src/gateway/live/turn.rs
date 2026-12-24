//! Turns of the real agent of Hermes, with callbacks in Rust and with a model that says what the test wants.

use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use ferrmes_objects::{Args, Error, Native, Result};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;

/// What the callbacks heard: the name of the callback and its arguments.
static HEARD: Mutex<Vec<(&str, String)>> = Mutex::new(Vec::new());

/// Prints its address, and answers the questions with these replies, one after the other.
const MODEL: &str = "import json, sys, threading
sys.path.insert(0, sys.argv[1])
import fake_llm
replies = [getattr(fake_llm, kind)(*[tuple(part) if type(part) is list else part for part in parts]) for kind, *parts in json.loads(sys.argv[2])]
print(fake_llm.FakeLLM(replies).url, flush=True)
threading.Event().wait()";

fn hear(name: &'static str, args: &Args) {
    let mut words: Vec<_> = args.items.iter().map(Val::repr).collect();
    words.extend(
        args.named
            .iter()
            .map(|(name, value)| format!("{name}={}", value.repr())),
    );
    let mut heard = HEARD.lock().unwrap_or_else(PoisonError::into_inner);
    heard.push((name, words.join(", ")));
}

macro_rules! hear {
    ($name:literal) => {
        Native::Function(|args, _| {
            Box::pin(async move {
                hear($name, &args);
                Ok(Val::None)
            })
        })
    };
}

const NAMES: Names = &[
    (
        "ferrmes.test:turn",
        Native::Function(|args, world| Box::pin(turn(args, world))),
    ),
    ("ferrmes.test:stream", hear!("stream")),
    ("ferrmes.test:progress", hear!("progress")),
    ("ferrmes.test:event", hear!("event")),
    ("ferrmes.test:status", hear!("status")),
    (
        "ferrmes.test:clarify",
        Native::Function(|args, _| {
            Box::pin(async move {
                hear("clarify", &args);
                Ok(Val::from_json(
                    json!({"outcome": "submitted", "answers": {"q0": "Blue"}}),
                ))
            })
        }),
    ),
    (
        "ferrmes.test:approve",
        Native::Function(|args, world| {
            Box::pin(async move {
                hear("approve", &args);
                let answer = world
                    .look_up("approval.gate:resolve_gateway_approval")
                    .await?;
                let args = Args::new(["chat-1".into(), "once".into()]);
                world.run(&answer, args).await
            })
        }),
    ),
];

/// One turn, in a thread of its own as in Hermes. The first argument is the agent, and the second one the question.
async fn turn(args: Args, world: &World) -> Result {
    let run = async |name: &str, args: Args| {
        let function = world.look_up(name).await?;
        world.run(&function, args).await
    };
    let key = || Val::from("chat-1");
    let place = ["platform", "chat_id", "session_key"].into_iter();
    let place = place.zip(["telegram", "5", "chat-1"]);
    let place = place.fold(Args::default(), |args, (name, value)| {
        args.with(name, value)
    });
    let set = run("gateway.session_context:set_session_vars", place).await?;
    let token = run(
        "approval.context:set_current_session_key",
        Args::new([key()]),
    )
    .await?;
    let approve = world.name("ferrmes.test:approve")?;
    run(
        "approval.gate:register_gateway_notify",
        Args::new([key(), approve]),
    )
    .await?;
    let history = Val::from_json(json!([]));
    let more = Args::new([args.items[1].clone()]).with("conversation_history", history);
    let result = world.call(&args.items[0], "run_conversation", more).await;
    run(
        "approval.gate:unregister_gateway_notify",
        Args::new([key()]),
    )
    .await?;
    run(
        "approval.context:reset_current_session_key",
        Args::new([token]),
    )
    .await?;
    run(
        "gateway.session_context:clear_session_vars",
        Args::new([set]),
    )
    .await?;
    result
}

/// A home with settings for a model that gives these replies.
pub(super) struct Home {
    /// The settings are in the environment of the test program, so there is one home at a time.
    _alone: MutexGuard<'static, ()>,
    pub(super) folder: TempDir,
    model: Child,
    url: String,
}

impl Home {
    pub(super) fn new(replies: &Value) -> Self {
        static ALONE: Mutex<()> = Mutex::new(());
        let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("test-kit");
        let mut model = Command::new("python3")
            .args(["-c", MODEL])
            .arg(kit.join("sessions"))
            .arg(replies.to_string())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut url = String::new();
        BufReader::new(model.stdout.take().unwrap())
            .read_line(&mut url)
            .unwrap();
        let folder = tempfile::tempdir().unwrap();
        let url = url.trim().to_owned();
        let settings = format!(
            "model:\n  provider: custom\n  base_url: {url}\n  default: fake\n  api_key: key-1\n  context_length: 200000\n\
             approvals:\n  mode: manual\n"
        );
        fs::write(folder.path().join("config.yaml"), settings).unwrap();
        Self {
            _alone: ALONE.lock().unwrap_or_else(PoisonError::into_inner),
            folder,
            model,
            url,
        }
    }

    pub(super) fn agent(&self) -> Agent {
        let home = self.folder.path().to_str().unwrap();
        for (name, value) in [
            ("HERMES_HOME", home),
            ("HOME", home),
            ("HERMES_DISABLE_LAZY_INSTALLS", "1"),
        ] {
            environ::set(name, Some(value));
        }
        Agent::new(|| {
            let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("test-kit/venv/bin");
            let python: PathBuf = kit.join("python");
            Ok(launch::run_script(
                python.to_str().unwrap(),
                &kit.join("hermes"),
            ))
        })
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.model.kill().ok();
        self.model.wait().ok();
    }
}

/// Runs work with an agent that has all callbacks.
fn with_agent<W: Future<Output = Result> + Send + 'static>(
    replies: &Value,
    work: impl FnOnce(World, Val) -> W + Send + 'static,
) -> Val {
    let home = Home::new(replies);
    let world = World::with_rules(names().chain([NAMES]), pieces::with_helpers(), environ::get);
    world.connect(Arc::new(home.agent()));
    let own = world.clone();
    let url = home.url.clone();
    let start = async move {
        let class = own.look_up("run_agent:AIAgent").await?;
        let scope = own.look_up("persistence_assembly:profile_scope").await?;
        let scope = own.run(&scope, Args::default()).await?;
        let store = own.look_up("persistence_assembly:open_persistence").await?;
        let store = own.run(&store, Args::new([scope])).await?;
        let mut args = Args::default()
            .with("persistence", store)
            .with("quiet_mode", true);
        for (name, value) in [
            ("model", "fake"),
            ("provider", "custom"),
            ("base_url", &url),
            ("api_key", "key-1"),
            ("session_id", "session-1"),
            ("platform", "local"),
        ] {
            args = args.with(name, value);
        }
        let agent = own.run(&class, args).await?;
        for (field, name) in [
            ("stream_delta_callback", "stream"),
            ("tool_progress_callback", "progress"),
            ("event_callback", "event"),
            ("status_callback", "status"),
            ("clarify_callback", "clarify"),
        ] {
            let function = own.name(&format!("ferrmes.test:{name}"))?;
            own.set(&agent, field, function).await?;
        }
        work(own, agent).await
    };
    let work = async move {
        tokio::time::timeout(Duration::from_secs(60), start)
            .await
            .unwrap_or_else(|_| Err(Error::new("test:TooLate", "the turn does not end")))
    };
    world.block_on(&Runtime::new().unwrap(), work).unwrap()
}

async fn ask(world: &World, agent: &Val, question: &str) -> Result {
    let thread = world.look_up("asyncio:to_thread").await?;
    let turn = world.name("ferrmes.test:turn")?;
    let args = Args::new([turn, agent.clone(), question.into()]);
    world.run(&thread, args).await
}

#[test]
#[ignore = "needs the Hermes of test-kit/make_env.sh"]
fn the_agent_answers_uses_tools_and_asks() {
    let color = json!({"questions": [{"question": "Which color?", "choices": ["Red", "Blue"]}]});
    let command = json!({"command": "rm -rf /tmp/hko-nothing && echo it-works-$((40+2))"});
    let replies = json!([
        ["text", "Good morning"],
        ["tools", ["clarify", color]],
        ["text", "I use this color."],
        ["tools", ["terminal", command]],
        ["text", "I looked at it."],
        ["tools", ["terminal", {"command": "sleep 30"}]],
        ["text", "I waited."],
    ]);
    let answers = with_agent(&replies, async |world, agent| {
        let mut answers = Vec::new();
        for question in ["Hello one", "Paint it", "Delete it"] {
            answers.push(ask(&world, &agent, question).await?);
        }
        let (own, waiting) = (world.clone(), agent.clone());
        let turn = world.start(async move { ask(&own, &waiting, "Wait please").await });
        while !has_heard("progress", "'sleep 30'") {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let stop = Args::new(["Stop now".into()]);
        world.call(&agent, "interrupt", stop).await?;
        answers.push(world.wait(turn).await?);
        Ok(answers.into_iter().collect())
    });
    let answers = answers.to_json().unwrap();
    let texts: Vec<_> = answers
        .as_array()
        .unwrap()
        .iter()
        .map(|answer| &answer["final_response"])
        .collect();
    assert_eq!(
        json!(texts),
        json!(["Good morning", "I use this color.", "I looked at it.", null])
    );
    assert_eq!(answers[3]["interrupted"], true);
    assert!(has_heard("stream", "'Good'"));
    assert!(has_heard("clarify", "Which color?"));
    assert!(has_heard("progress", "Blue"));
    assert!(has_heard("approve", "delete in root path"));
    assert!(has_heard("progress", "was approved by the user"));
    assert!(has_heard("progress", "[Command interrupted]"));
}

/// The profile that Python works for: its home, a password of it, and whether the process has many profiles.
const PROFILE: &str = "[str(__import__('hermes_constants').get_hermes_home()), \
     __import__('agent.secret_scope').secret_scope.get_secret('KEY'), \
     __import__('agent.secret_scope').secret_scope.is_multiplex_active()]";

#[test]
#[ignore = "needs the Hermes of test-kit/make_env.sh"]
fn the_agent_works_for_the_profile_of_the_caller() {
    let home = Home::new(&json!([]));
    let world = World::with_rules(names(), pieces::with_helpers(), environ::get);
    world.connect(Arc::new(home.agent()));
    let own = world.clone();
    let work = async move {
        let run = async |name: &str, args: Args| {
            let function = own.look_up(name).await?;
            own.run(&function, args).await
        };
        let python = async |code: &str| run("builtins:eval", Args::new([code.into()])).await;
        let mut seen = vec![python("1 + 1").await?];
        run(
            "agent.secret_scope:set_multiplex_active",
            Args::new([true.into()]),
        )
        .await?;
        let home = run(
            "hermes_constants:set_hermes_home_override",
            Args::new(["/one".into()]),
        )
        .await?;
        let secrets = Val::from_json(json!({"KEY": "of one"}));
        let secrets = run("agent.secret_scope:set_secret_scope", Args::new([secrets])).await?;
        seen.push(python(PROFILE).await?);
        // A change in Python on top of the ones of Rust.
        let change = python("__import__('hermes_scope').push_state(home='/two')").await?;
        seen.push(python(PROFILE).await?);
        seen.push(run("hermes_constants:get_hermes_home_override", Args::default()).await?);
        own.call(&change, "reset", Args::default()).await?;
        seen.push(run("hermes_constants:get_hermes_home_override", Args::default()).await?);
        run(
            "agent.secret_scope:reset_secret_scope",
            Args::new([secrets]),
        )
        .await?;
        seen.push(python("str(__import__('hermes_constants').get_hermes_home())").await?);
        run(
            "hermes_constants:reset_hermes_home_override",
            Args::new([home]),
        )
        .await?;
        seen.push(run("hermes_constants:get_hermes_home_override", Args::default()).await?);
        run(
            "agent.secret_scope:set_multiplex_active",
            Args::new([false.into()]),
        )
        .await?;
        seen.push(
            python("__import__('agent.secret_scope').secret_scope.is_multiplex_active()").await?,
        );
        Ok(seen.into_iter().collect())
    };
    let seen = world.block_on(&Runtime::new().unwrap(), work).unwrap();
    assert_eq!(
        seen.to_json().unwrap(),
        json!([
            2,
            ["/one", "of one", true],
            ["/two", "of one", true],
            "/two",
            "/one",
            "/one",
            null,
            false
        ])
    );
}

/// Whether this callback got a value with this text.
fn has_heard(name: &str, text: &str) -> bool {
    let heard = HEARD.lock().unwrap_or_else(PoisonError::into_inner);
    heard
        .iter()
        .any(|(other, words)| *other == name && words.contains(text))
}

#[test]
#[ignore = "writes a list"]
fn write_names() {
    let mut text = String::new();
    for rule in pieces::with_helpers() {
        text += &format!("rule\t{}\n", rule.name);
    }
    for (name, native) in names().flatten() {
        let kind = match native {
            Native::Function(_) => "function".to_owned(),
            Native::Class { .. } => "class".to_owned(),
            Native::Error(_) => "error".to_owned(),
            Native::Same(other) => format!("same\t{other}"),
            Native::Value(_) => "value".to_owned(),
            Native::Field(_) => "field".to_owned(),
        };
        text += &format!("native\t{name}\t{kind}\n");
    }
    fs::write("/tmp/names.tsv", text).unwrap();
}
