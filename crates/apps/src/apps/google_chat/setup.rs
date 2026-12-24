//! The command `/setup-files`: a person gives the bot a login, and the bot can then send files.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    files::{LOGIN, login_of},
    send::body,
};
use crate::{
    apps::{text::strip_start, things::say},
    commands::{
        function,
        loose::split_lines,
        step::{Step, except},
    },
    python::{is_space, strip},
    rules::{HermesError, Rule, live::Live, macros::flow, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.google_chat.setup_files:handle_setup_files_command",
        |call| {
            let (text, address): (String, Option<String>) =
                (call.get("raw_text")?, call.get("sender_email")?);
            let address = address.filter(|address| !address.is_empty());
            let setup = Setup {
                me: Live::argument(&call, "adapter"),
                person: address.map(|address| strip(&address).to_lowercase()),
            };
            let text = strip(&text);
            let what = text
                .split_once(is_space)
                .map_or("", |(_, what)| strip_start(what));
            setup.run(what).await.map(|()| true)
        }
    ),
    flow!(
        "plugins.platforms.google_chat.setup_files:_run_captured",
        |call| async { printed(&Live::argument(call, "fn")).await }
    ),
];

/// Runs a helper of the login in a thread of its own, and gives what it prints.
async fn printed(helper: &Live<'_>) -> Step<Value> {
    let own =
        |name: &str| helper.other(&format!("plugins.platforms.google_chat.setup_files:{name}"));
    let paper = own("io.StringIO").part_of("", ()).await?;
    let mut args = vec![json!(helper)];
    args.extend(
        helper
            .given("args")
            .field::<Tuple<Vec<Value>>>("")
            .await?
            .items,
    );
    let work = async { own("asyncio.to_thread").call::<IgnoredAny>("", args).await };
    own("contextlib.redirect_stdout")
        .within("", [&paper], work)
        .await?;
    paper.call("getvalue", ()).await
}

struct Setup<'a> {
    me: Live<'a>,
    /// Without a name it is the login that all people share.
    person: Option<String>,
}

/// How a step of the login ended.
enum Ended {
    Printed(String),
    /// The helper wanted to stop the program. That is its way to say that something is wrong.
    Stopped,
    /// The person knows about the problem already.
    Failed,
}

impl Setup<'_> {
    async fn run(&self, what: &str) -> Step<()> {
        match what {
            "" => self.show().await,
            "start" => {
                if !self.has_secret().await? {
                    return self.say("no_client_credentials", json!({})).await;
                }
                match self.step("start", "get_auth_url", None).await? {
                    Ended::Printed(text) => {
                        let lines = split_lines(strip(&text));
                        let Some(line) = lines.last() else {
                            return Err(HermesError::new(
                                "builtins:IndexError",
                                "list index out of range",
                            ));
                        };
                        self.say("start_instructions", json!({"auth_url": line}))
                            .await
                    }
                    Ended::Stopped => self.say("start_failed", json!({})).await,
                    Ended::Failed => Ok(()),
                }
            }
            "revoke" => {
                let text = match self.step("revoke", "revoke", None).await? {
                    Ended::Failed => return Ok(()),
                    Ended::Stopped => self.text("revoke_completed").await?,
                    Ended::Printed(text) if strip(&text).is_empty() => self.text("revoked").await?,
                    Ended::Printed(text) => strip(&text).to_owned(),
                };
                self.keep(None).await?;
                self.say("done_output", json!({"output": text})).await
            }
            code => self.take(code).await,
        }
    }

    async fn show(&self) -> Step<()> {
        let has_secret = self.has_secret().await?;
        let file = self.file().await?;
        let has_login = file.call("exists", ()).await?
            && self
                .me
                .other(&format!("{LOGIN}load_user_credentials"))
                .make("", [&self.person])
                .await?
                .is_some();
        if has_login {
            let who = match &self.person {
                Some(person) => person.clone(),
                None => self.text("who_shared").await?,
            };
            let place: String = self.me.function("builtins:str", [&file]).await?;
            return self
                .say("active", json!({"who": who, "token_path": place}))
                .await;
        }
        let key = if has_secret {
            "not_authorized_yet"
        } else {
            "not_configured"
        };
        self.say(key, json!({})).await
    }

    /// Takes the code of Google, or the address of the page with the code.
    async fn take(&self, code: &str) -> Step<()> {
        let printed = match self
            .step("exchange", "exchange_auth_code", Some(code))
            .await?
        {
            Ended::Printed(text) => text,
            Ended::Stopped => return self.say("exchange_failed", json!({})).await,
            Ended::Failed => return Ok(()),
        };
        // The next file goes with the new login, without a new start of the gateway.
        let work = async {
            let Some((login, service)) = login_of(&self.me, self.person.as_deref()).await? else {
                return Ok(false);
            };
            self.keep(Some((&login, &service))).await?;
            self.say("authorized", json!({})).await?;
            Step::Ok(true)
        };
        match except(work.await)? {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(
                    "[GoogleChat] post-exchange creds load failed: {}",
                    error.text()
                );
            }
        }
        let place: String = self
            .me
            .function("builtins:str", [self.file().await?])
            .await?;
        let named = json!({"token_path": place, "output": strip(&printed)});
        self.say("exchanged_not_loaded", named).await
    }

    /// Runs a helper of the login. It prints its result.
    async fn step(&self, step: &str, helper: &str, code: Option<&str>) -> Step<Ended> {
        let mut args = vec![json!(self.me.other(&format!("{LOGIN}{helper}")))];
        args.extend(code.map(Value::from));
        args.push(json!(self.person));
        let printed = self
            .me
            .function(
                "plugins.platforms.google_chat.setup_files:_run_captured",
                args,
            )
            .await;
        let error = match except(printed)? {
            Ok(text) => return Ok(Ended::Printed(text)),
            Err(error) if error.is("builtins:SystemExit") => return Ok(Ended::Stopped),
            Err(error) => error.text(),
        };
        tracing::warn!("[GoogleChat] /setup-files {step} failed: {error}");
        let key = if step == "revoke" {
            "revoke_error"
        } else {
            "helper_error"
        };
        self.say(key, json!({"error": error})).await?;
        Ok(Ended::Failed)
    }

    /// Keeps or forgets a login. The login of another person stays.
    async fn keep(&self, new: Option<(&Live<'_>, &Live<'_>)>) -> Step<()> {
        let (login, service) = (json!(new.map(|new| new.0)), json!(new.map(|new| new.1)));
        let Some(person) = &self.person else {
            self.me.set("_user_credentials", login).await?;
            return self.me.set("_user_chat_api", service).await;
        };
        let rows = [
            ("_user_creds_by_email", login),
            ("_user_chat_api_by_email", service),
        ];
        for (table, value) in rows {
            if new.is_some() {
                self.me.put(table, person, value).await?;
            } else {
                self.me
                    .later(&format!("{table}.pop"), (person, Value::Null))
                    .await?;
            }
        }
        Ok(())
    }

    /// The file with the login.
    async fn file(&self) -> Step<Live<'_>> {
        self.me
            .other(&format!("{LOGIN}_token_path"))
            .part_of("", [&self.person])
            .await
    }

    async fn has_secret(&self) -> Step<bool> {
        self.me
            .other(&format!("{LOGIN}_client_secret_path"))
            .part_of("", ())
            .await?
            .call("exists", ())
            .await
    }

    async fn text(&self, key: &str) -> Step<String> {
        say(&self.me, &format!("{TEXTS}{key}"), json!({})).await
    }

    async fn say(&self, key: &str, named: Value) -> Step<()> {
        let text = say(&self.me, &format!("{TEXTS}{key}"), named).await?;
        let thread: Value = self.me.given("thread_id").field("").await?;
        let sent = self
            .me
            .part_of(
                "_create_message",
                (self.me.given("chat_id"), body(text, &thread)),
            )
            .await;
        if let Err(error) = except(sent)? {
            tracing::debug!(
                "[GoogleChat] /setup-files reply send failed: {}",
                error.text()
            );
        }
        Ok(())
    }
}

const TEXTS: &str = "platform.google_chat.setup_files.";
