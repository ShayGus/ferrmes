//! The connection to the server: its start, its end, and the lines that go in and out.

use serde_json::{Value, json};

use super::HERE;
use crate::{
    apps::things::say,
    commands::step::{Step, except, is_a},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Bytes, Truth, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.irc.adapter:IRCAdapter._fail",
        |call, code: Value, message: Value, retryable: Value| async {
            let me = Live::argument(call, "self");
            let named = json!({"retryable": retryable});
            me.call_named::<Value>("_set_fatal_error", (code, message), named)
                .await?;
            Ok(false)
        }
    ),
    flow!(
        "plugins.platforms.irc.adapter:IRCAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.irc.adapter:IRCAdapter.disconnect",
        |call| async { disconnect(&Live::argument(call, "self")).await }
    ),
    // IRC cannot show that somebody writes.
    flow!(
        "plugins.platforms.irc.adapter:IRCAdapter.send_typing",
        |_call| async { Ok(()) }
    ),
    flow!(
        "plugins.platforms.irc.adapter:IRCAdapter._send_raw",
        |call, line: Value| async {
            let me = Live::argument(call, "self");
            let Some(writer) = open_writer(&me).await? else {
                return Ok(());
            };
            let line: Bytes = me.function(&format!("{HERE}_encode_line"), [line]).await?;
            writer.call::<Value>("write", [line]).await?;
            writer.call::<Value>("drain", ()).await?;
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.irc.adapter:IRCAdapter._receive_loop",
        |call| async {
            let me = Live::argument(call, "self");
            let heard = match except(receive(&me).await) {
                Ok(Err(error)) => {
                    tracing::error!("IRC: receive loop error: {}", error.text());
                    Ok(())
                }
                Ok(Ok(())) => Ok(()),
                // Somebody ended the task.
                Err(error) => Err(error),
            };
            lost(&me).await?;
            heard
        }
    ),
    flow!(
        "plugins.platforms.irc.adapter:_StandaloneConn.__init__",
        |call, reader: Value, writer: Value| async {
            let me = Live::argument(call, "self");
            me.set("reader", reader).await?;
            me.set("writer", writer).await?;
            let clock = me.other("asyncio:get_running_loop").part_of("", ()).await?;
            me.set("_loop", clock).await
        }
    ),
];

/// The way to the server, when it is open.
async fn open_writer<'a>(me: &Live<'a>) -> Step<Option<Live<'a>>> {
    let Some(writer) = me.child("_writer").await? else {
        return Ok(None);
    };
    let is_closed = !writer.is_true().await? || writer.call::<Truth>("is_closing", ()).await?.0;
    Ok((!is_closed).then_some(writer))
}

async fn fail(me: &Live<'_>, code: &str, text: &str, can_retry: bool) -> Step<bool> {
    let named = json!({"retryable": can_retry});
    let answer: Truth = me.call_named("_fail", (code, text), named).await?;
    Ok(answer.0)
}

async fn connect(me: &Live<'_>) -> Step<bool> {
    let field = async |name: &str| me.field::<Value>(name).await;
    let write = async |line: String| me.call::<Value>("_send_raw", [line]).await.map(drop);
    let (server, channel) = (field("server").await?, field("channel").await?);
    if !is_true(&server) || !is_true(&channel) {
        tracing::error!("IRC: server and channel must be configured");
        let why = "IRC_SERVER and IRC_CHANNEL must be set";
        return fail(me, "config_missing", why, false).await;
    }
    let (name, server) = (str_of(&field("nickname").await?), str_of(&server));
    // Two profiles must not use the same name on one server.
    let lock = (
        "irc",
        format!("{server}:{name}"),
        format!("IRC identity {name}@{server}"),
    );
    if !me.call::<Truth>("_acquire_platform_lock", lock).await?.0 {
        return Ok(false);
    }
    let port = str_of(&field("port").await?);
    if let Err(error) = except(open(me).await)? {
        let why = error.text();
        tracing::error!("IRC: failed to connect to {server}:{port} — {why}");
        return fail(me, "connect_failed", &why, true).await;
    }
    let password = field("server_password").await?;
    if is_true(&password) {
        write(format!("PASS {}", str_of(&password))).await?;
    }
    write(format!("NICK {name}")).await?;
    write(format!("USER {name} 0 * :Hermes Agent")).await?;
    let work = me.later("_receive_loop", ()).await?;
    let start = me.other(&format!("{HERE}asyncio.create_task"));
    me.set("_recv_task", start.later("", [work]).await?).await?;
    let welcome = me.later("_registration_event.wait", ()).await?;
    let wait = me.other(&format!("{HERE}asyncio.wait_for"));
    let welcome = wait.call_named::<Value>("", [welcome], json!({"timeout": 30.0}));
    if let Err(error) = welcome.await {
        if !is_a(me, &error, &["builtins:TimeoutError"]).await? {
            return Err(error);
        }
        tracing::error!("IRC: registration timed out");
        me.call::<Value>("disconnect", ()).await?;
        let why = "IRC server did not send RPL_WELCOME";
        return fail(me, "registration_timeout", why, true).await;
    }
    let password = field("nickserv_password").await?;
    if is_true(&password) {
        write(format!("PRIVMSG NickServ :IDENTIFY {}", str_of(&password))).await?;
        // The service needs some time before the bot can go into a channel.
        me.function::<Value>(&format!("{HERE}asyncio.sleep"), [2])
            .await?;
    }
    let channel = str_of(&channel);
    write(format!("JOIN {channel}")).await?;
    me.call::<Value>("_mark_connected", ()).await?;
    let own = str_of(&field("_current_nick").await?);
    tracing::info!("IRC: connected to {server}:{port} as {own}, joined {channel}");
    me.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

/// Opens the connection.
async fn open(me: &Live<'_>) -> Step<()> {
    let secret = me.other(&format!("{HERE}_ssl_ctx"));
    let secret = secret.make("", [me.given("self.use_tls")]).await?;
    let place = (me.given("self.server"), me.given("self.port"));
    let open = me.other(&format!("{HERE}asyncio.open_connection"));
    let work = open.later_named("", place, json!({"ssl": secret})).await?;
    let ways = me
        .other(&format!("{HERE}asyncio.wait_for"))
        .part_of_named("", [work], json!({"timeout": 30.0}))
        .await?;
    me.set("_reader", ways.item(0).await?).await?;
    me.set("_writer", ways.item(1).await?).await
}

async fn disconnect(me: &Live<'_>) -> Step<()> {
    except(me.call::<Value>("_release_platform_lock", ()).await)?.ok();
    me.call::<Value>("_mark_disconnected", ()).await?;
    if let Some(writer) = open_writer(me).await? {
        let goodbye = async {
            let text = say(me, "platform.irc.quit_message", json!({})).await?;
            me.call::<Value>("_send_raw", [format!("QUIT :{text}")])
                .await?;
            me.function::<Value>(&format!("{HERE}asyncio.sleep"), [0.5])
                .await
        };
        except(goodbye.await)?.ok();
        let close = async {
            writer.call::<Value>("close", ()).await?;
            writer.call::<Value>("wait_closed", ()).await
        };
        except(close.await)?.ok();
    }
    let task = me.child("_recv_task").await?;
    let end = me.other(&format!("{HERE}cancel_task"));
    end.call::<Value>("", [task]).await?;
    me.set("_reader", Value::Null).await?;
    me.set("_writer", Value::Null).await?;
    me.set("_registered", false).await?;
    me.call::<Value>("_registration_event.clear", ()).await?;
    Ok(())
}

/// Reads until the server closes the connection.
async fn receive(me: &Live<'_>) -> Step<()> {
    let mut open = Vec::new();
    while let Some(reader) = me.child("_reader").await? {
        if reader.call::<Truth>("at_eof", ()).await?.0 {
            break;
        }
        let data: Bytes = reader.call("read", [4096]).await?;
        if data.0.is_empty() {
            break;
        }
        open.extend(data.0);
        while let Some(end) = open.windows(2).position(|end| end == b"\r\n") {
            let line = String::from_utf8_lossy(&open[..end]).into_owned();
            open.drain(..end + 2);
            if let Err(error) = except(me.call::<Value>("_handle_line", [line]).await)? {
                tracing::warn!("IRC: error handling line: {}", error.text());
            }
        }
    }
    Ok(())
}

/// Tells the gateway that the connection ended, when nobody asked for it.
async fn lost(me: &Live<'_>) -> Step<()> {
    if !me.field::<Truth>("is_connected").await?.0 {
        return Ok(());
    }
    tracing::warn!("IRC: connection lost, marking disconnected");
    let what = ("connection_lost", "IRC connection closed unexpectedly");
    me.call_named::<Value>("_set_fatal_error", what, json!({"retryable": true}))
        .await?;
    me.call::<Value>("_notify_fatal_error", ()).await?;
    Ok(())
}
