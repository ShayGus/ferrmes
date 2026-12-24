//! One message to IRC over a connection of its own. The bot has another name there, because a name can be only one time
//! on a server.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{App, Extra};
use crate::gateway::{
    apps::{
        irc::{Line, in_one_line, parts, room_for, without_marks},
        text::strip_end,
    },
    commands::step::{Step, except, is_a},
    python::{first_letters, is_true, repr, str_of},
    rules::{Rule, live::Live, macros::flow, values::Bytes},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.irc.adapter:_standalone_send",
        |call, chat_id: Option<String>, message: String| {
            send(App::of(call, HERE), chat_id.unwrap_or_default(), message)
        }
    ),
    flow!(
        "plugins.platforms.irc.adapter:_sa_error",
        |call, detail: String| async move { problem(&Live::argument(call, "detail"), &detail).await }
    ),
    flow!(
        "plugins.platforms.irc.adapter:_sa_register",
        |call, nick_base: String, server_password: Value| async move {
            sign_in(
                &Live::argument(call, "conn"),
                &nick_base,
                &str_of(&server_password),
            )
            .await
        }
    ),
    flow!(
        "plugins.platforms.irc.adapter:_sa_join",
        |call, target: String| async move { join(&Live::argument(call, "conn"), &target).await }
    ),
    flow!(
        "plugins.platforms.irc.adapter:_StandaloneConn.raw",
        |call, line: String| async move { say(&Live::argument(call, "self"), &line).await }
    ),
    flow!(
        "plugins.platforms.irc.adapter:_StandaloneConn.close",
        |call| async { close(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.irc.adapter:_StandaloneConn.pump",
        |call, timeout: f64| async move {
            let line = Live::argument(call, "self");
            let end = end_of(&line, timeout).await?;
            loop {
                match next(&line, end).await? {
                    Next::Command(word) => {
                        let result = line.given("on_msg").make("", [word]).await?;
                        if let Some(result) = result {
                            return Ok(json!(result));
                        }
                    }
                    Next::Nothing => return Ok(Value::Null),
                    Next::End => return Ok(json!(own(&line, "_EOF"))),
                }
            }
        }
    ),
];

const HERE: &str = "plugins.platforms.irc.adapter:";
/// The usual name of the bot.
const NAME: &str = "hermes-bot";
/// Many servers take at most this many letters for a name.
const MOST_OF_NAME: usize = 30;

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{HERE}{name}"))
}

async fn problem(near: &Live<'_>, detail: &str) -> Step<Value> {
    let text = format!("IRC standalone send: {detail}");
    own(near, "send_error").call("", [text]).await
}

/// Sends one line.
async fn say(line: &Live<'_>, text: &str) -> Step<()> {
    let bytes = Bytes(format!("{text}\r\n").into_bytes());
    line.call::<IgnoredAny>("writer.write", [bytes]).await?;
    line.call::<IgnoredAny>("writer.drain", ()).await?;
    Ok(())
}

async fn close(line: &Live<'_>) -> Step<()> {
    let work = async {
        line.call::<IgnoredAny>("writer.close", ()).await?;
        let work = line.later("writer.wait_closed", ()).await?;
        wait::<IgnoredAny>(line, json!(work), 5.0).await
    };
    // A connection that is broken cannot say goodbye.
    except(work.await).map(|_| ())
}

/// Waits for some work of Python, but not longer than these seconds.
async fn wait<T: serde::de::DeserializeOwned>(near: &Live<'_>, work: Value, most: f64) -> Step<T> {
    let wait = own(near, "asyncio.wait_for");
    wait.call_named("", [work], json!({"timeout": most})).await
}

/// What the server says next.
enum Next {
    /// The name or the number of a command.
    Command(String),
    /// Nothing until the end of the time.
    Nothing,
    /// The server closed the connection.
    End,
}

/// The time after these seconds, on the clock of the connection.
async fn end_of(line: &Live<'_>, seconds: f64) -> Step<f64> {
    Ok(line.call::<f64>("_loop.time", ()).await? + seconds)
}

/// The next command. The server also asks if the bot is still there, and this answers it.
async fn next(line: &Live<'_>, end: f64) -> Step<Next> {
    loop {
        let left = end - line.call::<f64>("_loop.time", ()).await?;
        if left <= 0.0 {
            return Ok(Next::Nothing);
        }
        let read = line
            .later("reader.readuntil", [Bytes(b"\r\n".to_vec())])
            .await?;
        let raw: Bytes = match wait(line, json!(read), left).await {
            Ok(raw) => raw,
            Err(error) if is_a(line, &error, &["builtins:TimeoutError"]).await? => {
                return Ok(Next::Nothing);
            }
            Err(error) if is_a(line, &error, &["asyncio:IncompleteReadError"]).await? => {
                return Ok(Next::End);
            }
            Err(error) => return Err(error),
        };
        let raw = String::from_utf8_lossy(&raw.0);
        let said = Line::of(raw.trim_end_matches(['\r', '\n']));
        if said.command != "PING" {
            return Ok(Next::Command(said.command));
        }
        let word = said.params.first().map_or("", String::as_str);
        say(line, &format!("PONG :{word}")).await?;
    }
}

/// Gives the server the name of the bot, and another one when the name is taken. The result is `None` or the problem.
async fn sign_in(line: &Live<'_>, base: &str, password: &str) -> Step<Value> {
    let mut tries = 0;
    let cut = |name: String| first_letters(&name, MOST_OF_NAME).to_owned();
    let name = cut(format!("{base}-cron"));
    if !password.is_empty() {
        say(line, &format!("PASS {}", in_one_line(password))).await?;
    }
    say(line, &format!("NICK {name}")).await?;
    say(line, &format!("USER {name} 0 * :Hermes Agent (cron)")).await?;
    let end = end_of(line, 15.0).await?;
    loop {
        let command = match next(line, end).await? {
            Next::Command(command) => command,
            Next::Nothing => {
                return problem(line, "registration timeout (no RPL_WELCOME)").await;
            }
            Next::End => {
                return problem(line, "server closed connection during registration").await;
            }
        };
        match command.as_str() {
            "001" => return Ok(Value::Null),
            "432" | "433" => {
                tries += 1;
                if tries > 5 {
                    return problem(line, "too many nick collisions").await;
                }
                let name = cut(format!("{base}-cron-{tries}"));
                say(line, &format!("NICK {name}")).await?;
            }
            "464" | "465" => {
                let text = format!("server rejected client ({command})");
                return problem(line, &text).await;
            }
            _ => {}
        }
    }
}

/// Goes into a channel, because many channels take no text from outside. Only a clear no of the server is a problem.
async fn join(line: &Live<'_>, target: &str) -> Step<Value> {
    say(line, &format!("JOIN {target}")).await?;
    let end = end_of(line, 5.0).await?;
    while let Next::Command(command) = next(line, end).await? {
        match command.as_str() {
            "403" | "405" | "471" | "473" | "474" | "475" => {
                let text = format!("JOIN {target} rejected ({command})");
                return problem(line, &text).await;
            }
            "366" | "JOIN" => break,
            _ => {}
        }
    }
    Ok(Value::Null)
}

/// A setting of the environment, or else of the file.
async fn setting(
    app: &App<'_>,
    extra: &Extra<'_>,
    name: &str,
    key: &str,
    other: Value,
) -> Step<Value> {
    let read = app.own("_env_or_extra");
    read.call("", (&extra.all, name, key, other)).await
}

/// Where a text goes.
struct Place {
    server: Value,
    port: i64,
    /// A channel or a person.
    target: String,
}

impl Place {
    /// `chat` is empty for the usual channel. The second kind of result is what is wrong with the settings.
    async fn of(app: &App<'_>, extra: &Extra<'_>, chat: String) -> Step<Result<Self, String>> {
        let near = &app.settings;
        let place = app.own("_server_channel").part_of("", [near]).await?;
        let (server, channel): (Value, Value) = (place.value(0).await?, place.value(1).await?);
        if !is_true(&server) || !is_true(&channel) {
            let text = "IRC_SERVER and IRC_CHANNEL must be configured";
            return Ok(Err(text.to_owned()));
        }
        let port = setting(app, extra, "IRC_PORT", "port", 6697.into()).await?;
        let number = near.function::<i64>("builtins:int", [&port]).await;
        let wrong = ["builtins:TypeError", "builtins:ValueError"];
        let port = match number {
            Ok(number) => number,
            Err(error) if is_a(near, &error, &wrong).await? => {
                return Ok(Err(format!("invalid port {}", repr(&port))));
            }
            Err(error) => return Err(error),
        };
        let target = if chat.is_empty() {
            str_of(&channel)
        } else {
            chat
        };
        Ok(Ok(Self {
            server,
            port,
            target,
        }))
    }
}

async fn is_secure(app: &App<'_>, extra: &Extra<'_>) -> Step<bool> {
    let read = app.own("_get_scoped_secret");
    let word: Option<String> = read.call("", ["IRC_USE_TLS"]).await?;
    Ok(match word {
        Some(word) => matches!(word.to_lowercase().as_str(), "1" | "true" | "yes"),
        None => is_true(&extra.or("use_tls", true).await?),
    })
}

/// Opens the connection.
async fn connect<'a>(app: &App<'a>, place: &Place, is_secure: bool) -> Step<Live<'a>> {
    let lock = app.own("_ssl_ctx").make("", [is_secure]).await?;
    let open = app.own("asyncio.open_connection");
    let work = open
        .later_named("", (&place.server, place.port), json!({"ssl": lock}))
        .await?;
    let wait = app.own("asyncio.wait_for");
    let both = wait
        .part_of_named("", [work], json!({"timeout": 15.0}))
        .await?;
    let both = (both.item(0).await?, both.item(1).await?);
    app.own("_StandaloneConn").part_of("", both).await
}

/// Tells the server who the bot is, and goes into the channel. The result is a problem, or a value that is false.
async fn enter(
    app: &App<'_>,
    extra: &Extra<'_>,
    line: &Live<'_>,
    base: &str,
    target: &str,
) -> Step<Value> {
    let password = async |name, key| setting(app, extra, name, key, "".into()).await;
    let of_server = password("IRC_SERVER_PASSWORD", "server_password").await?;
    let args = (line, base, of_server);
    let refused: Value = app.own("_sa_register").call("", args).await?;
    if is_true(&refused) {
        return Ok(refused);
    }
    let of_name = password("IRC_NICKSERV_PASSWORD", "nickserv_password").await?;
    if is_true(&of_name) {
        let of_name = in_one_line(&str_of(&of_name));
        say(line, &format!("PRIVMSG NickServ :IDENTIFY {of_name}")).await?;
        app.own("asyncio.sleep").call::<IgnoredAny>("", [2]).await?;
    }
    if target.starts_with(['#', '&', '+', '!']) {
        return app.own("_sa_join").call("", (line, target)).await;
    }
    Ok(Value::Null)
}

/// Says the text and goes away.
async fn talk(app: &App<'_>, line: &Live<'_>, target: &str, message: &str) -> Step<Value> {
    let text = without_marks(message);
    let lines = text
        .split('\n')
        .map(|text| strip_end(&in_one_line(text)).to_owned());
    let lines: Vec<_> = lines
        .flat_map(|text| parts(&text, room_for(target)))
        .collect();
    for text in &lines {
        say(line, &format!("PRIVMSG {target} :{text}")).await?;
        app.own("asyncio.sleep")
            .call::<IgnoredAny>("", [0.3])
            .await?;
    }
    if lines.is_empty() {
        return problem(line, "empty message after stripping").await;
    }
    let bye: String = app
        .own("t")
        .call("", ["platform.irc.standalone_quit"])
        .await?;
    say(line, &format!("QUIT :{bye}")).await?;
    let read = line.later("reader.read", [1024]).await?;
    match wait::<IgnoredAny>(line, json!(read), 2.0).await {
        Err(error) if !is_a(line, &error, &["builtins:TimeoutError"]).await? => return Err(error),
        _ => {}
    }
    let id: Value = app.own("_ms_id").call("", ()).await?;
    Ok(json!({"success": true, "message_id": id}))
}

async fn send(app: App<'_>, chat: String, message: String) -> Step<Value> {
    let near = &app.settings;
    let extra = app.extra().await?;
    let place = match Place::of(&app, &extra, chat).await? {
        Ok(place) => place,
        Err(text) => return problem(near, &text).await,
    };
    let is_secure = is_secure(&app, &extra).await?;
    let target = &place.target;
    // With such a letter in the name, a text could give commands to the server.
    if target.contains(['\r', '\n', '\0', ' ']) {
        return problem(near, "chat_id contains illegal IRC characters").await;
    }
    let base = setting(&app, &extra, "IRC_NICKNAME", "nickname", NAME.into()).await?;
    let base = str_of(&base);
    // There must be room for the end of the name.
    let base = first_letters(
        base.trim_end_matches(|c: char| c.is_ascii_digit() || "_-".contains(c)),
        24,
    );
    let base = if base.is_empty() { NAME } else { base };
    let line = match except(connect(&app, &place, is_secure).await)? {
        Ok(line) => line,
        Err(error) => {
            let text = format!("IRC standalone connect failed: {}", error.text());
            return app.problem(&text).await;
        }
    };
    let work = async {
        let refused = enter(&app, &extra, &line, base, target).await?;
        if is_true(&refused) {
            return Ok(refused);
        }
        talk(&app, &line, target, &message).await
    };
    let done = work.await;
    line.call::<IgnoredAny>("close", ()).await?;
    match except(done)? {
        Ok(sent) => Ok(sent),
        Err(error) => {
            tracing::debug!("IRC standalone send raised: {}", error.text());
            let text = format!("IRC standalone send failed: {}", error.text());
            app.problem(&text).await
        }
    }
}
