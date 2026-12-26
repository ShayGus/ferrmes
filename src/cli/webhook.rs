//! The webhook spelling, aliases and diagnostics from Hermes Agent v1.0.8.
//! See test-kit/HERMES-LICENSE for the upstream MIT notice.

mod help;

use std::{fmt, process::ExitCode};

use clap::Args;
use ferrmes_channels::{WebhookSubscription, WebhookSubscriptions};

use crate::gateway::{GatewayError, HomeSources};

#[derive(Args)]
pub(super) struct Options {
    // argparse accepts abbreviated flags, interleaved positionals and negative
    // chat IDs. Preserve the arguments until the subcommand is known.
    #[arg(hide = true, allow_hyphen_values = true)]
    arguments: Vec<String>,
}

// Arguments can contain the signing key.
impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options").finish_non_exhaustive()
    }
}

impl Options {
    pub(super) async fn run(self, home: HomeSources) -> Result<ExitCode, GatewayError> {
        self.dispatch(home.setup_path(), None).await
    }

    async fn dispatch(
        self,
        home: impl Future<Output = Result<std::path::PathBuf, GatewayError>>,
        registered: Option<fn(&str) -> bool>,
    ) -> Result<ExitCode, GatewayError> {
        match parse(self.arguments) {
            Ok(Parsed::Command(command)) => Ok(match registered {
                Some(lookup) => command.run_with_plugins(home.await?, lookup).await,
                None => command.run(home.await?).await,
            }),
            Ok(Parsed::Help(text)) => {
                print!("{text}");
                Ok(ExitCode::SUCCESS)
            }
            Err(error) => {
                eprintln!("{error}");
                Ok(ExitCode::from(2))
            }
        }
    }
}

enum Parsed {
    Help(&'static str),
    Command(WebhookSubscriptions),
}

const SUBSCRIBE: &[&str] = &[
    "--help",
    "--prompt",
    "--events",
    "--description",
    "--skills",
    "--deliver",
    "--deliver-chat-id",
    "--secret",
    "--signature",
    "--route-profile",
    "--deliver-only",
    "--mirror-to-session",
    "--script",
    "--cron-job",
    "--batch-window",
    "--batch-max",
];

fn flag_like(word: &str, choices: &[&str]) -> bool {
    // argparse treats a negative numeric prefix as a value, including
    // negative chat IDs and scientific notation. A recognized --flag=value
    // stays one option even when the value contains spaces.
    let Some(rest) = word.strip_prefix('-') else {
        return false;
    };
    if rest.is_empty()
        || rest
            .strip_prefix('.')
            .unwrap_or(rest)
            .starts_with(char::is_numeric)
    {
        return false;
    }
    !word.contains(' ') || (word.contains('=') && !matches!(resolve(word, choices), Ok(None)))
}

fn resolve<'a>(word: &str, choices: &[&'a str]) -> Result<Option<&'a str>, String> {
    let flag = word.split_once('=').map_or(word, |(name, _)| name);
    if flag == "-h" {
        return Ok(Some("--help"));
    }
    if let Some(&exact) = choices.iter().find(|&&choice| flag == choice) {
        return Ok(Some(exact));
    }
    if !flag.starts_with("--") {
        return Ok(None);
    }
    let matches: Vec<_> = choices
        .iter()
        .copied()
        .filter(|s| s.starts_with(flag))
        .collect();
    match matches.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        _ => Err(format!(
            "ambiguous option: {word} could match {}",
            matches.join(", ")
        )),
    }
}

fn set_value(
    subscription: &mut WebhookSubscription,
    flag: &str,
    value: String,
) -> Result<(), String> {
    match flag {
        "--prompt" => subscription.prompt = value,
        "--events" => subscription.events = value,
        "--description" => subscription.description = value,
        "--skills" => subscription.skills = value,
        "--deliver" => subscription.deliver = value,
        "--deliver-chat-id" => subscription.deliver_chat_id = value,
        "--secret" => subscription.secret = value,
        "--route-profile" => subscription.route_profile = Some(value),
        "--script" => subscription.script = value,
        "--cron-job" => subscription.cron_job = value,
        "--batch-window" => subscription.set_window(&value)?,
        "--batch-max" => subscription.set_maximum(&value)?,
        "--signature" => subscription.set_signature(value)?,
        _ => return Err(format!("unrecognized argument: {flag}")),
    }
    Ok(())
}

fn unexpected(words: &[String]) -> String {
    format!(
        "{}\nhermes: error: unrecognized arguments: {}",
        super::USAGE,
        words.join(" ")
    )
}

fn usage(help: &str) -> &str {
    help.split_once("\n\n").map_or(help, |(usage, _)| usage)
}

fn explicit(flag: &str, value: &str) -> String {
    let label = if flag == "--help" { "-h/--help" } else { flag };
    format!("argument {label}: ignored explicit argument '{value}'")
}

fn parse(words: Vec<String>) -> Result<Parsed, String> {
    let mut words = words.into_iter().peekable();
    let mut unexpected_words = vec![];
    while let Some(flag) = words.next_if(|word| flag_like(word, &["--help"])) {
        if flag != "--" && resolve(&flag, &["--help"])?.is_some() {
            if let Some((_, value)) = flag.split_once('=') {
                return Err(format!(
                    "{}\nhermes webhook: error: {}",
                    usage(help::HELP),
                    explicit("--help", value)
                ));
            }
            return Ok(Parsed::Help(help::HELP));
        }
        unexpected_words.push(flag);
    }
    let Some(action) = words.next() else {
        return if unexpected_words.is_empty() {
            Ok(Parsed::Help(help::USAGE))
        } else {
            Err(unexpected(&unexpected_words))
        };
    };
    let (action, help) = match action.as_str() {
        "subscribe" | "add" => ("subscribe", help::HELP_SUBSCRIBE),
        "list" | "ls" => ("list", help::HELP_LIST),
        "remove" | "rm" => ("remove", help::HELP_REMOVE),
        "test" => ("test", help::HELP_TEST),
        "pending" => ("pending", help::HELP_PENDING),
        "flush" => ("flush", help::HELP_FLUSH),
        _ => return Err(help::unknown(&action)),
    };
    parse_action(action, help, words, unexpected_words)
}

fn parse_action(
    action: &str,
    help: &'static str,
    mut words: std::iter::Peekable<impl Iterator<Item = String>>,
    mut unexpected_words: Vec<String>,
) -> Result<Parsed, String> {
    let choices: &[&str] = match action {
        "subscribe" => SUBSCRIBE,
        "test" => &["--help", "--payload"],
        _ => &["--help"],
    };
    let usage = usage(help);
    let error = |message: &str| format!("{usage}\nhermes webhook {action}: error: {message}");
    let mut subscription = WebhookSubscription::default();
    let mut payload = String::new();
    let mut name = None;
    let mut positional = false;
    while let Some(word) = words.next() {
        if !positional && word == "--" {
            positional = true;
            continue;
        }
        if positional || !flag_like(&word, choices) {
            if name.is_none() && action != "list" {
                name = Some(word);
            } else {
                unexpected_words.push(word);
            }
            continue;
        }
        let attached = word.split_once('=').map(|(_, value)| value);
        let Some(flag) = resolve(&word, choices).map_err(|s| error(&s))? else {
            unexpected_words.push(word);
            continue;
        };
        if matches!(flag, "--help" | "--deliver-only" | "--mirror-to-session") {
            if let Some(value) = attached {
                return Err(error(&explicit(flag, value)));
            }
            match flag {
                "--help" => return Ok(Parsed::Help(help)),
                "--deliver-only" => subscription.deliver_only = true,
                _ => subscription.mirror_to_session = true,
            }
            continue;
        }
        let value = attached
            .map(str::to_owned)
            .or_else(|| words.next_if(|next| !flag_like(next, choices)))
            .ok_or_else(|| error(&format!("argument {flag}: expected one argument")))?;
        if flag == "--payload" {
            payload = value;
        } else {
            set_value(&mut subscription, flag, value)
                .map_err(|s| error(&format!("argument {flag}: {s}")))?;
        }
    }
    if action != "list" && name.is_none() {
        return Err(error("the following arguments are required: name"));
    }
    if !unexpected_words.is_empty() {
        return Err(unexpected(&unexpected_words));
    }
    let name = name.unwrap_or_default();
    Ok(Parsed::Command(match action {
        "list" => WebhookSubscriptions::List,
        "remove" => WebhookSubscriptions::Remove(name),
        "test" => WebhookSubscriptions::Test { name, payload },
        "pending" => WebhookSubscriptions::Pending(name),
        "flush" => WebhookSubscriptions::Flush(name),
        _ => {
            subscription.name = name;
            WebhookSubscriptions::Subscribe(Box::new(subscription))
        }
    }))
}

#[tokio::test]
async fn hermes_webhook_cli_checks_registered_destinations_for_add_and_list() {
    use clap::Parser as _;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join("config.yaml"),
        "platforms:\n  webhook:\n    enabled: true\n",
    )
    .unwrap();
    for arguments in [
        vec![
            "ferrmes",
            "webhook",
            "subscribe",
            "sample",
            "--deliver",
            "custom_chat",
        ],
        vec!["ferrmes", "webhook", "list"],
    ] {
        let super::Command::Webhook(options) = super::Cli::parse_from(arguments).command else {
            panic!()
        };
        let result = options
            .dispatch(
                std::future::ready(Ok(home.path().to_owned())),
                Some(|target| {
                    CALLS.fetch_add(1, Ordering::Relaxed);
                    target == "custom_chat"
                }),
            )
            .await
            .unwrap();
        assert_eq!(result, ExitCode::SUCCESS);
    }
    let saved: serde_json::Value = serde_json::from_slice(
        &std::fs::read(home.path().join("webhook_subscriptions.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved["sample"]["deliver"], "custom_chat");
    assert_eq!(CALLS.load(Ordering::Relaxed), 2);
}
