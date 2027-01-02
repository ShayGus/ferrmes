//! Interactive setup and the dashboard's JSON event stream.
mod environment;
mod wizard;

use std::{
    fs,
    io::{self, IsTerminal},
    path::PathBuf,
    process::ExitCode,
};

use qrcode::{QrCode, render::unicode::Dense1x2};
use serde_json::{Value, json};
use tokio::task::spawn_blocking;

pub(crate) use self::environment::variables;
use self::{environment::Environment, wizard::Terminal};
use super::{
    WhatsAppChannel, WhatsAppSettings, native,
    reservation::Reservation,
    s,
    session::{self, storage_error},
    settings::Mode,
};
use crate::ConnectError;

/// What a person reads who starts a setup without a terminal (`_require_tty`).
pub(crate) fn needs_terminal(command: &str) -> String {
    format!(
        "Error: 'ferrmes {command}' requires an interactive terminal.
It cannot be run through a pipe or non-interactive subprocess.
Run it directly in your terminal instead."
    )
}

impl WhatsAppChannel {
    /// Run the interactive `hermes whatsapp` setup for one profile. The optional
    /// executable is used only if `WhatsApp` requests passkey verification.
    pub async fn setup(home: PathBuf, passkey_browser: Option<PathBuf>) -> ExitCode {
        if !io::stdin().is_terminal() {
            eprintln!("{}", needs_terminal("whatsapp"));
            return ExitCode::FAILURE;
        }
        match interactive(home.clone(), passkey_browser).await {
            Err(SetupError::Full) => {
                let notice = ferrmes_storage::disk_space::disk_notice(
                    &home,
                    "This command could not finish.",
                    None,
                );
                eprintln!("Error: {notice}");
                ExitCode::FAILURE
            }
            Err(SetupError::Connection(error)) => {
                println!("\n✗ {error}");
                ExitCode::SUCCESS
            }
            Ok(()) => ExitCode::SUCCESS,
        }
    }
}

impl WhatsAppSettings {
    /// Run the dashboard's noninteractive pairing and emit one bridge event at
    /// a time. The caller owns the dashboard reservation and display of the QR
    /// code. Do not log the QR payload. No passkey browser is used here.
    ///
    /// # Errors
    ///
    /// Fails on session contention, failed storage, or an incomplete link.
    pub async fn pair_json(&self, mut emit: impl FnMut(Value) + Send) -> Result<(), ConnectError> {
        let lease = Reservation::pairing(self).await?;
        native::check_transport()?;
        native::check_store(self).await?;
        let settings = self.clone();
        let stop = tokio_util::sync::CancellationToken::new();
        let _cancel = stop.clone().drop_guard();
        let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            let copy = settings.clone();
            tokio::task::spawn_blocking(move || {
                session::prepare(&copy.session, session::private(&copy))
            })
            .await
            .map_err(storage_error)?
            .map_err(storage_error)?;
            let result = if stop.is_cancelled() {
                Ok(())
            } else {
                native::pair::pair(&settings, None, Some(stop), &mut |event| {
                    drop(sender.send(event));
                })
                .await
            };
            lease.release().await;
            result
        });
        while let Some(event) = events.recv().await {
            emit(event);
        }
        task.await.map_err(storage_error)?
    }
}

#[derive(Debug)]
enum SetupError {
    Full,
    Connection(ConnectError),
}

impl From<ConnectError> for SetupError {
    fn from(error: ConnectError) -> Self {
        Self::Connection(error)
    }
}

impl From<io::Error> for SetupError {
    fn from(error: io::Error) -> Self {
        if ferrmes_storage::disk_space::no_space_error(&error) {
            Self::Full
        } else {
            Self::Connection(storage_error(error))
        }
    }
}

struct Plan {
    config: Environment,
    settings: WhatsAppSettings,
    mode: Mode,
}

fn configure(home: PathBuf) -> Result<Option<Plan>, SetupError> {
    let mut config = Environment::load(home.clone())?;
    let mut terminal = Terminal {
        input: &mut io::stdin().lock(),
        output: &mut io::stdout().lock(),
    };
    writeln!(
        terminal.output,
        "\n❖ ferrmes WhatsApp Setup\n{}",
        "=".repeat(50)
    )?;
    let Some(mode) = terminal.configure(&mut config)? else {
        return Ok(None);
    };
    // The CLI uses the historical location. The gateway honors a populated
    // legacy location but otherwise uses platforms/whatsapp/session.
    let extra = json!({
        "session_path":home.join("whatsapp/session"),
    });
    let variables = config.values.clone();
    let settings = WhatsAppSettings::read(
        home,
        extra
            .as_object()
            .ok_or_else(|| storage_error("Invalid WhatsApp settings"))?,
        move |name| {
            variables
                .get(name)
                .cloned()
                .or_else(|| std::env::var(name).ok())
        },
    )?;
    Ok(Some(Plan {
        config,
        settings,
        mode,
    }))
}

enum Choice {
    Keep,
    Pair,
}

fn choose(settings: &WhatsAppSettings, terminal: &mut Terminal<'_>) -> io::Result<Choice> {
    let session = &settings.session;
    session::protect(session, session::private(settings))?;
    if session.join("creds.json").exists() {
        writeln!(terminal.output, "✓ Existing WhatsApp session found")?;
        if !terminal.confirm("\n  Re-pair? This will clear the existing session. [y/N] ")? {
            return Ok(Choice::Keep);
        }
        fs::remove_dir_all(session)?;
        writeln!(terminal.output, "  ✓ Session cleared")?;
    }
    session::prepare(session, session::private(settings))?;
    Ok(Choice::Pair)
}

fn show(event: &Value) {
    match s(&event["event"]) {
        "started" => println!(
            "📱 WhatsApp pairing mode\n📁 Session: {}\n",
            s(&event["session"])
        ),
        "qr" => match QrCode::new(s(&event["qr"])) {
            Ok(qr) => {
                let image = qr
                    .render::<Dense1x2>()
                    .dark_color(Dense1x2::Light)
                    .light_color(Dense1x2::Dark)
                    .module_dimensions(1, 1)
                    .build();
                println!(
                    "\n📱 Scan this QR code with WhatsApp on your phone:\n\n{image}\n\nWaiting for scan...\n"
                );
            }
            Err(error) => eprintln!("{error}"),
        },
        "connected" => println!("✅ WhatsApp connected!\n✅ Pairing complete. Credentials saved."),
        "error" if event["passkey"] == true => {
            let message = s(&event["error"]);
            eprintln!(
                "WhatsApp passkey verification failed: Error: {}",
                if message.is_empty() {
                    "unknown error"
                } else {
                    message
                }
            );
        }
        "error" => match s(&event["error"]) {
            "logged_out" => {
                println!("❌ Logged out. Delete session and restart to re-authenticate.");
            }
            "passkey_required" => eprintln!(
                "WhatsApp requires passkey verification. Pair with --passkey-browser and a local Chrome/Edge executable."
            ),
            message => println!("❌ {message}"),
        },
        _ => (),
    }
}

async fn complete(settings: &WhatsAppSettings) -> Result<bool, ConnectError> {
    let dir = settings.session.clone();
    if !spawn_blocking(move || session::paired(&dir))
        .await
        .map_err(storage_error)?
    {
        return Ok(false);
    }
    let store = native::open(&settings.session).await?;
    native::linked(&store).await
}

async fn enable(
    mut config: Environment,
    settings: &WhatsAppSettings,
    fresh: bool,
    success: bool,
) -> Result<bool, SetupError> {
    if !success || !complete(settings).await? {
        return Ok(false);
    }
    if fresh
        || !config
            .value("WHATSAPP_ENABLED")
            .eq_ignore_ascii_case("true")
    {
        spawn_blocking(move || config.save("WHATSAPP_ENABLED", "true"))
            .await
            .map_err(storage_error)??;
    }
    Ok(true)
}

async fn prepare_pairing(
    settings: &mut WhatsAppSettings,
    extra: &serde_json::Map<String, Value>,
) -> Result<Reservation, ConnectError> {
    native::check_transport()?;
    println!("✓ Bridge dependencies already installed");
    settings.version = super::settings::configured_version(extra)?;
    let lease = Reservation::pairing(settings).await?;
    native::check_store(settings).await?;
    Ok(lease)
}

async fn interactive(home: PathBuf, browser: Option<PathBuf>) -> Result<(), SetupError> {
    let Some(plan) = spawn_blocking(move || configure(home))
        .await
        .map_err(storage_error)??
    else {
        return Ok(());
    };
    let Plan {
        config,
        mut settings,
        mode,
    } = plan;
    let lease = prepare_pairing(&mut settings, &config.extra).await?;
    let copy = settings.clone();
    let (action, lease) = spawn_blocking(move || {
        let choice = choose(
            &copy,
            &mut Terminal {
                input: &mut io::stdin().lock(),
                output: &mut io::stdout().lock(),
            },
        )?;
        Ok::<_, io::Error>((choice, lease))
    })
    .await
    .map_err(storage_error)??;
    let fresh = matches!(action, Choice::Pair);
    let success = if fresh {
        wizard::instructions(mode);
        let paired = native::pair::pair(&settings, browser, None, &mut |event| show(&event)).await;
        println!();
        paired.is_ok()
    } else {
        true
    };
    let enabled = enable(config, &settings, fresh, success).await;
    lease.release().await;
    if !enabled? {
        if fresh {
            println!("⚠ Pairing may not have completed. Run 'ferrmes whatsapp' to try again.");
        } else {
            println!("Pairing is incomplete. Run 'ferrmes whatsapp' again and choose to re-pair.");
        }
        return Ok(());
    }
    if fresh {
        wizard::success(mode);
    } else {
        println!(
            "\n✓ WhatsApp is configured and paired!\n  Start the gateway with: ferrmes gateway run"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{io::Cursor, os::unix::fs::PermissionsExt as _};

    use super::*;
    use crate::{
        testing::{read_branded_json, read_json},
        whatsapp::strings,
    };

    #[test]
    fn mode_and_allowlist_prompts_match_hermes() {
        let cases: Value = read_json("whatsapp_cases.json");
        let answers: Value = read_branded_json("whatsapp_answers.json");
        for (index, case) in cases["setup"].as_array().unwrap().iter().enumerate() {
            let home = tempfile::tempdir().unwrap();
            let mut config = Environment {
                home: home.path().to_owned(),
                values: std::collections::BTreeMap::default(),
                extra: serde_json::Map::default(),
            };
            if case["variables"].is_object() {
                config.values = serde_json::from_value(case["variables"].clone()).unwrap();
            }
            let mut inputs = String::new();
            for reply in strings(&case["replies"]) {
                inputs.push_str(reply);
                inputs.push('\n');
            }
            let mut input = Cursor::new(inputs);
            let mut output = Vec::new();
            let mut terminal = Terminal {
                input: &mut input,
                output: &mut output,
            };
            let mode = terminal
                .configure(&mut config)
                .unwrap()
                .map(|m| if m == Mode::Bot { "bot" } else { "self-chat" });
            let actual = json!({"output":String::from_utf8(output).unwrap(),"mode":mode,"variables":config.values});
            pretty_assertions::assert_eq!(actual, answers["setup"][index], "setup case {index}");
            let expected: std::collections::BTreeMap<_, _> = answers["setup"][index]["variables"]
                .as_object()
                .unwrap()
                .iter()
                .filter(|(key, value)| case["variables"][*key] != **value)
                .map(|(key, value)| (key.clone(), value.as_str().unwrap().to_owned()))
                .collect();
            let path = home.path().join(".env");
            if expected.is_empty() {
                assert!(!path.try_exists().unwrap());
            } else {
                let persisted =
                    ferrmes_settings::env_values(home.path(), &std::collections::BTreeMap::new())
                        .unwrap();
                assert_eq!(persisted, expected);
            }
        }
    }

    #[tokio::test]
    async fn hermes_invalid_version_leaves_missing_and_existing_sessions_untouched() {
        let home = tempfile::tempdir().unwrap();
        let mut settings = crate::whatsapp::tests::read(home.path(), &json!({}));
        let extra = json!({"web_version":"bad"});
        for existing in [false, true] {
            if existing {
                fs::create_dir_all(&settings.session).unwrap();
                fs::set_permissions(&settings.session, fs::Permissions::from_mode(0o755)).unwrap();
            }
            assert!(matches!(
                prepare_pairing(&mut settings, extra.as_object().unwrap()).await,
                Err(ConnectError::Fatal {
                    code: "whatsapp_web_version_invalid",
                    ..
                })
            ));
            assert_eq!(settings.session.exists(), existing);
            assert!(!home.path().join("locks").exists());
            if existing {
                assert_eq!(
                    fs::metadata(&settings.session)
                        .unwrap()
                        .permissions()
                        .mode()
                        & 0o777,
                    0o755
                );
            }
        }
    }

    #[tokio::test]
    async fn hermes_native_pairing_checks_storage_before_repair() {
        let home = tempfile::tempdir().unwrap();
        let settings = crate::whatsapp::tests::read(home.path(), &json!({}));
        fs::create_dir_all(settings.session.parent().unwrap()).unwrap();
        fs::write(&settings.session, b"existing").unwrap();
        assert!(native::check_store(&settings).await.is_err());
        assert_eq!(fs::read(&settings.session).unwrap(), b"existing");
    }

    #[tokio::test]
    async fn hermes_old_session_stays_intact_until_explicit_repair() {
        let home = tempfile::tempdir().unwrap();
        let settings = crate::whatsapp::tests::read(home.path(), &json!({}));
        fs::create_dir_all(&settings.session).unwrap();
        let creds = settings.session.join("creds.json");
        let old = r#"{"me":{"id":"15550000001@s.whatsapp.net"},"account":{}}"#;
        fs::write(&creds, old).unwrap();
        native::check_store(&settings).await.unwrap();
        fs::set_permissions(&settings.session, fs::Permissions::from_mode(0o755)).unwrap();
        let mut output = Vec::new();
        let mut input = Cursor::new("n\n");
        assert!(matches!(
            choose(
                &settings,
                &mut Terminal {
                    input: &mut input,
                    output: &mut output
                }
            )
            .unwrap(),
            Choice::Keep
        ));
        assert!(!settings.session.join(session::DATABASE).exists());
        if session::private(&settings) {
            assert_eq!(
                fs::metadata(&settings.session)
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
        }
        assert!(!complete(&settings).await.unwrap());
        assert_eq!(fs::read_to_string(&creds).unwrap(), old);
        let mut input = Cursor::new("yes\n");
        assert!(matches!(
            choose(
                &settings,
                &mut Terminal {
                    input: &mut input,
                    output: &mut output
                }
            )
            .unwrap(),
            Choice::Pair
        ));
        assert!(!creds.exists());
        assert!(settings.session.join(session::DATABASE).is_file());
    }

    #[tokio::test]
    async fn customer_facing_yaml_and_enablement_follow_pairing() {
        let home = tempfile::tempdir().unwrap();
        let config = |extra: Value| Environment {
            home: home.path().to_owned(),
            values: std::collections::BTreeMap::from([
                ("WHATSAPP_MODE".into(), "bot".into()),
                ("WHATSAPP_ALLOWED_USERS".into(), "15550000002".into()),
            ]),
            extra: extra.as_object().unwrap().clone(),
        };
        for (mode, users, all, warn) in [
            ("bot", "123, *,456", "false", true),
            ("bot", "123", "true", true),
            ("self-chat", "*", "false", false),
        ] {
            let mut env = config(json!({}));
            for (key, value) in [
                ("WHATSAPP_MODE", mode),
                ("WHATSAPP_ALLOWED_USERS", users),
                ("WHATSAPP_ALLOW_ALL_USERS", all),
            ] {
                env.values.insert(key.into(), value.into());
            }
            let mut output = Vec::new();
            Terminal {
                input: &mut Cursor::new("n\n"),
                output: &mut output,
            }
            .configure(&mut env)
            .unwrap();
            assert_eq!(
                String::from_utf8(output)
                    .unwrap()
                    .contains("This bot answers anyone and has no home channel"),
                warn
            );
        }
        for (extra, should_warn) in [
            (json!({"allow_from":["*"]}), true),
            (
                json!({"allow_from":"*","home_channel":{"chat_id":"123@s.whatsapp.net"}}),
                false,
            ),
            (json!({"allow_from":"15550000002"}), false),
        ] {
            let mut output = Vec::new();
            let mut input = Cursor::new("n\n");
            let mut terminal = Terminal {
                input: &mut input,
                output: &mut output,
            };
            terminal.configure(&mut config(extra)).unwrap();
            assert_eq!(
                String::from_utf8(output)
                    .unwrap()
                    .matches("This bot answers anyone and has no home channel")
                    .count(),
                usize::from(should_warn)
            );
        }
        let path = home.path().join(".env");
        let settings = crate::whatsapp::tests::read(home.path(), &json!({}));
        session::prepare(&settings.session, true).unwrap();
        assert!(
            !enable(config(json!({})), &settings, false, true)
                .await
                .unwrap()
        );
        assert!(!path.exists());
        native::save_synthetic_device(&settings.session).await;
        assert!(
            !enable(config(json!({})), &settings, true, false)
                .await
                .unwrap()
        );
        assert!(!path.exists());
        for fresh in [false, true] {
            assert!(
                enable(config(json!({})), &settings, fresh, true)
                    .await
                    .unwrap()
            );
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                "WHATSAPP_ENABLED=true\n"
            );
        }
    }
}
