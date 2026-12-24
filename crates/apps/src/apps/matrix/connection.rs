//! The connection to Matrix: the login, the keys for encrypted rooms, the loop that asks the server for news, and the
//! work that goes on beside it.

use serde_json::{Value, json};

use super::{HERE, begin::is_missing};
use crate::{
    commands::{
        function,
        step::{Step, except, is_a, log_error},
    },
    python::{class_name, is_true, str_of},
    rules::{HermesError, Rule, live::Live, macros::flow},
};

/// The module, for its log.
const MODULE: &str = "plugins.platforms.matrix.adapter";
const JOIN: &str =
    "plugins.platforms.matrix.adapter:MatrixAdapter._schedule_invite_join.<locals>._join_invite";
const REDACT: &str = "plugins.platforms.matrix.adapter:MatrixAdapter._schedule_reaction_redaction.<locals>._redact_later";
const RECEIPT: &str =
    "plugins.platforms.matrix.adapter:MatrixAdapter._background_read_receipt.<locals>._send";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.disconnect",
        |call| async { disconnect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._abort_connect",
        |call| async {
            if let Some(keys) = Live::optional(call, "crypto_db") {
                keys.run("stop", ()).await?;
            }
            Live::argument(call, "api").run("session.close", ()).await?;
            Step::Ok(false)
        }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._connect_authenticate",
        |call| async { login(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._connect_initial_sync",
        |call| async { first_sync(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._sync_loop",
        |call| async { ask_for_news(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._dispatch_sync",
        |call| async { give_news(&Live::argument(call, "self")).await }
    )
    .keeps(&["sync_data"]),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._connect_setup_e2ee",
        |call| async { encrypt(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._e2ee_setup_failed",
        |call, what: String| async {
            let me = Live::argument(call, "self");
            let error: Value = me.function("builtins:str", [me.given("exc")]).await?;
            let hint = hint(&me).await?;
            let error = str_of(&error);
            if is_optional(&me).await? {
                tracing::warn!(
                    "Matrix: failed to {what} optional E2EE client; continuing without encrypted-room support: \
                     {error}. {hint}"
                );
                me.set("_encryption", false).await?;
                return Ok(json!(true));
            }
            tracing::error!("Matrix: failed to {what} E2EE client: {error}. {hint}");
            me.call("_abort_connect", [me.given("api")]).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._extract_server_ed25519",
        |call| {
            // The key with which the device signs.
            let any = Live::name(&call, "builtins:str");
            async {
                let Some(device) = Live::optional(&call, "device_keys_obj") else {
                    return Ok(Value::Null);
                };
                let Some(keys) = device.child("keys").await? else {
                    return Ok(Value::Null);
                };
                if !keys.is_true().await? {
                    return Ok(Value::Null);
                }
                let pairs = any.other("builtins:list");
                let pairs = pairs
                    .part_of("", [keys.part_of("items", ()).await?])
                    .await?;
                for pair in pairs.items().await? {
                    let name: String = any.call("", [pair.item(0).await?]).await?;
                    if name.starts_with("ed25519:") {
                        return any.call("", [pair.item(1).await?]).await;
                    }
                }
                Step::Ok(Value::Null)
            }
            .await
        }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._query_own_device_keys",
        |call| async {
            let client = Live::argument(call, "client");
            own_keys(&client).await.map(|keys| json!(keys))
        }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._reverify_keys_after_upload",
        |call, local_ed25519: Value| async {
            check_after_upload(&Live::argument(call, "self"), &local_ed25519).await
        }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._verify_device_keys_on_server",
        |call| async { check_keys(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._reset_crypto_store_if_device_changed",
        |call, device_id: Value| async {
            let store = Live::argument(call, "crypto_store");
            if !is_true(&device_id) {
                return Ok(false);
            }
            let known: Value = match except(store.call("get_device_id", ()).await)? {
                Ok(known) => known,
                Err(error) => {
                    tracing::warn!("Matrix: could not read stored device ID: {}", error.text());
                    return Ok(false);
                }
            };
            if !is_true(&known) || known == device_id {
                return Ok(false);
            }
            tracing::warn!(
                "Matrix: access token belongs to a new device ({} -> {}) — resetting local Olm account so fresh \
                 identity keys are generated for this device",
                str_of(&known),
                str_of(&device_id)
            );
            store.run("delete", ()).await?;
            Step::Ok(true)
        }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._migrate_legacy_crypto_pickle",
        |call, acct_id: String, pickle_key: String| async {
            use_new_key(&Live::argument(call, "self"), &acct_id, &pickle_key).await
        }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._repickle_crypto_sessions",
        |call, acct_id: Value, legacy_key: Value, pickle_key: Value| async {
            let store = Live::argument(call, "crypto_db");
            for (table, class) in [
                ("crypto_olm_session", "Session"),
                ("crypto_megolm_inbound_session", "InboundGroupSession"),
                ("crypto_megolm_outbound_session", "OutboundGroupSession"),
            ] {
                let class = store.other(&format!("olm:{class}"));
                write_again(&store, table, &class, [&acct_id, &legacy_key, &pickle_key]).await?;
            }
            Step::Ok(())
        }
    ),
    flow!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._verify_or_bootstrap_cross_signing",
        |call| async { prove_device(&Live::argument(call, "olm")).await }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._schedule_invite_join",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let room = me.given("room_id");
                let is_open = !room.is_true().await?
                    || me.says("_joined_rooms.__contains__", [&room]).await?;
                if is_open {
                    return Ok(());
                }
                if let Some(task) = me.make("_invite_join_tasks.get", [&room]).await?
                    && !task.says("done", ()).await?
                {
                    return Ok(());
                }
                let known = json!({
                    "self": me, "room_id": room, "is_direct": me.given("is_direct"), "inviter": me.given("inviter"),
                });
                let task = start(&me, JOIN, known).await?;
                me.put("_invite_join_tasks", room, task).await
            }
            .await
        }
    ),
    flow!(JOIN, |call| async {
        let me = Live::argument(call, "self");
        let room = me.given("room_id");
        let work = async {
            let join = me.later("_join_room_by_id", [&room]).await?;
            let is_in: Value = wait(&me, join, 45.0).await?;
            let is_talk =
                me.given("is_direct").is_true().await? && me.given("inviter").is_true().await?;
            if is_true(&is_in) && is_talk {
                me.run("_record_dm_room", (&room, me.given("inviter")))
                    .await?;
            }
            Step::Ok(())
        };
        let done = match work.await {
            Err(error) if is_a(&me, &error, &["builtins:TimeoutError"]).await? => {
                let room: Value = room.field("").await?;
                tracing::warn!("Matrix: timed out joining invite {}", str_of(&room));
                Ok(())
            }
            done => done,
        };
        // `pop` would give this task, and a task cannot wait for itself.
        if me.says("_invite_join_tasks.__contains__", [&room]).await? {
            me.run("_invite_join_tasks.__delitem__", [&room]).await?;
        }
        done
    }),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._schedule_reaction_redaction",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let [room, event, why] =
                    ["room_id", "reaction_event_id", "reason"].map(|name| me.given(name));
                let known =
                    json!({"self": me, "room_id": room, "reaction_event_id": event, "reason": why});
                let task = start(&me, REDACT, known).await?;
                let tasks = me.part("_reaction_redaction_tasks").await?;
                tasks.run("add", [&task]).await?;
                task.run("add_done_callback", [tasks.part("discard").await?])
                    .await
            }
            .await
        }
    ),
    flow!(REDACT, |call, reaction_event_id: Value| async {
        let me = Live::argument(call, "self");
        let event = str_of(&reaction_event_id);
        let work = async {
            let delay: Value = me.field("_reaction_redaction_delay_seconds").await?;
            if is_true(&delay) {
                me.function::<()>(&format!("{HERE}asyncio.sleep"), [delay])
                    .await?;
            }
            let args = (
                me.given("room_id"),
                me.given("reaction_event_id"),
                me.given("reason"),
            );
            me.says("_redact_reaction", args).await
        };
        match except(work.await)? {
            Ok(true) => {}
            Ok(false) => tracing::debug!("Matrix: failed to redact reaction {event}"),
            Err(error) => tracing::debug!(
                "Matrix: delayed reaction redaction failed for {event}: {}",
                error.text()
            ),
        }
        Step::Ok(())
    }),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._background_read_receipt",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let known = json!({"self": me, "room_id": me.given("room_id"), "event_id": me.given("event_id")});
                let work = me.callback(RECEIPT, known, &[]).await?;
                let Some(work) = work else { return Ok(()) };
                let work = work.later("", ()).await?;
                let start = me.other(&format!("{HERE}asyncio.ensure_future"));
                start.later("", [work]).await.map(drop)
            }
            .await
        }
    ),
    flow!(RECEIPT, |call| async {
        let me = Live::argument(call, "self");
        let work = me.make(
            "send_read_receipt",
            (me.given("room_id"), me.given("event_id")),
        );
        if let Err(error) = except(work.await)? {
            tracing::debug!("Matrix: background read receipt failed: {}", error.text());
        }
        Step::Ok(())
    }),
];

/// Starts a function of this file as a task.
async fn start<'a>(me: &Live<'a>, name: &str, known: Value) -> Step<Live<'a>> {
    let none = || HermesError::new("builtins:RuntimeError", format!("{name} did not start"));
    let work = me.callback(name, known, &[]).await?.ok_or_else(none)?;
    let work = work.later("", ()).await?;
    let start = me.other(&format!("{HERE}asyncio.create_task"));
    start.later("", [work]).await?.ok_or_else(none)
}

/// `asyncio.wait_for(work, timeout=seconds)`.
async fn wait(me: &Live<'_>, work: Option<Live<'_>>, seconds: f64) -> Step<Value> {
    let wait = me.other(&format!("{HERE}asyncio.wait_for"));
    wait.call_named("", [work], json!({"timeout": seconds}))
        .await
}

/// An error for the log. The text of an error can have the login of the proxy.
async fn shown(me: &Live<'_>, error: &HermesError) -> Step<(String, bool)> {
    let own = |name: &str| me.other(&format!("{HERE}{name}"));
    let proxy: Value = me.field("_proxy_url").await?;
    let server: Value = me.field("_homeserver").await?;
    let proxy: Value = own("matrix_redaction_proxy")
        .call("", (proxy, server))
        .await?;
    let text: Value = own("describe_proxy_error").call("", (error, proxy)).await?;
    Ok(if is_true(&text) {
        (str_of(&text), true)
    } else {
        (error.text(), false)
    })
}

async fn hint(me: &Live<'_>) -> Step<String> {
    me.other(&format!("{HERE}_E2EE_INSTALL_HINT"))
        .field("")
        .await
}

async fn is_optional(me: &Live<'_>) -> Step<bool> {
    let mode: Value = me.field("_e2ee_mode").await?;
    Ok(mode == "optional")
}

async fn abort(me: &Live<'_>, api: &Live<'_>) -> Step<bool> {
    me.call("_abort_connect", [api]).await
}

/// The client of the library, its line to the server, and what it knows about the rooms.
async fn new_client<'a>(me: &Live<'a>) -> Step<[Live<'a>; 3]> {
    let own = |name: &str| me.other(&format!("{HERE}{name}"));
    let proxy: Value = me.field("_proxy_url").await?;
    let session = own("_create_matrix_session").part_of("", [proxy]).await?;
    let token: Value = me.field("_access_token").await?;
    let token = if is_true(&token) { token } else { json!("") };
    let named = json!({
        "base_url": me.part("_homeserver").await?,
        "token": token,
        "client_session": session,
    });
    let api = me
        .other("mautrix.api:HTTPAPI")
        .part_of_named("", (), named)
        .await?;
    let rooms = me
        .other("mautrix.client.state_store:MemoryStateStore")
        .part_of("", ())
        .await?;
    let place = me
        .other("mautrix.client.state_store:MemorySyncStore")
        .part_of("", ())
        .await?;
    let user: Value = me.field("_user_id").await?;
    let user = if is_true(&user) { user } else { json!("") };
    let device: Value = me.field("_device_id").await?;
    let named = json!({
        "mxid": own("UserID").part_of("", [user]).await?,
        "device_id": is_true(&device).then_some(device),
        "api": api,
        "state_store": rooms,
        "sync_store": place,
    });
    let client = me
        .other("mautrix.client:Client")
        .part_of_named("", (), named)
        .await?;
    Ok([client, api, rooms])
}

async fn connect(me: &Live<'_>) -> Step<bool> {
    let own = |name: &str| me.other(&format!("{HERE}{name}"));
    me.set("_device_id_unverified", false).await?;
    if me.child("_client").await?.is_some()
        && let Err(error) = except(me.run("disconnect", ()).await)?
    {
        tracing::warn!(
            "Matrix: error disconnecting before reconnect: {}",
            error.text()
        );
    }
    let server: Value = me.field("_homeserver").await?;
    if !is_true(&server) {
        tracing::error!("Matrix: homeserver URL not configured");
        return Ok(false);
    }
    // The folder is of the profile that connects, and a profile that is gone does not come back by this.
    let folder = me.part_of("_resolve_store_dir", ()).await?;
    own("mkdir_under_hermes_home").run("", [folder]).await?;
    let [client, api, rooms] = new_client(me).await?;
    me.set("_client", &client).await?;
    if !me.says("_connect_authenticate", (&client, &api)).await? {
        return Ok(false);
    }
    let gives = me.child("_message_handler").await?.is_some();
    let args = (
        &client,
        me.child("_store_dir").await?,
        me.field::<Value>("_user_id").await?,
    );
    me.run_named("_catch_up.prepare_store", args, json!({"inbound": gives}))
        .await?;
    if me.is_on("_encryption").await?
        && !me
            .says("_connect_setup_e2ee", (&client, &api, &rooms))
            .await?
    {
        return Ok(false);
    }
    // Without this one, the bot gets no invitation.
    let invitations = me.other("mautrix.client.dispatcher:MembershipEventDispatcher");
    client.run("add_dispatcher", [invitations]).await?;
    for (event, work) in [
        (own("EventType.ROOM_MESSAGE"), "_on_room_message"),
        (own("EventType.REACTION"), "_on_reaction"),
        (
            me.other("mautrix.client:InternalEventType.INVITE"),
            "_on_invite",
        ),
    ] {
        let args = (event, me.part(work).await?);
        client
            .run_named("add_event_handler", args, json!({"wait_sync": true}))
            .await?;
    }
    let now: Value = own("time.time").call("", ()).await?;
    me.set("_startup_ts", now).await?;
    me.run("_catch_up.start_connect", ()).await?;
    me.run("_reset_clock_skew_detector", ()).await?;
    me.set("_closing", false).await?;
    me.run("_connect_initial_sync", [&client]).await?;
    if me.is_on("_encryption").await?
        && let Some(keys) = client.child("crypto").await?
        && keys.is_true().await?
        && let Err(error) = except(keys.run("share_keys", ()).await)?
    {
        tracing::warn!("Matrix: initial key share failed: {}", error.text());
    }
    let work = me.later("_sync_loop", ()).await?;
    let task = own("asyncio.create_task").later("", [work]).await?;
    me.set("_sync_task", task).await?;
    me.run("_mark_connected", ()).await?;
    me.run("_wire_plugin_handlers", [me.child("_client").await?])
        .await?;
    Ok(true)
}

async fn disconnect(me: &Live<'_>) -> Step<()> {
    me.set("_closing", true).await?;
    me.run("_catch_up.flush_backlog", ()).await?;
    if let Some(task) = me.child("_sync_task").await?
        && task.is_true().await?
        && !task.says("done", ()).await?
    {
        task.run("cancel", ()).await?;
        // The end of the task is an error too, and nobody reads it here.
        drop(task.call::<Value>("", ()).await);
    }
    let invitations = me.part_of("_invite_join_tasks.values", ()).await?;
    let reactions = me.part("_reaction_redaction_tasks").await?;
    for tasks in [invitations, reactions] {
        let tasks = me
            .other("builtins:list")
            .part_of("", [tasks])
            .await?
            .items()
            .await?;
        for task in &tasks {
            if !task.says("done", ()).await? {
                task.run("cancel", ()).await?;
            }
        }
        if !tasks.is_empty() {
            let wait = me.other(&format!("{HERE}asyncio.gather"));
            wait.run_named("", &tasks, json!({"return_exceptions": true}))
                .await?;
        }
    }
    me.run("_invite_join_tasks.clear", ()).await?;
    me.run("_reaction_redaction_tasks.clear", ()).await?;
    if let Some(keys) = me.child("_crypto_db").await?
        && keys.is_true().await?
        && let Err(error) = except(keys.run("stop", ()).await)?
    {
        tracing::debug!(
            "Matrix: could not close crypto DB on disconnect: {}",
            error.text()
        );
    }
    if let Some(client) = me.child("_client").await?
        && client.is_true().await?
    {
        // A session that is closed already is as good.
        drop(except(client.run("api.session.close", ()).await)?);
        me.set("_client", Value::Null).await?;
    }
    tracing::info!("Matrix: disconnected");
    Ok(())
}

/// Logs in with the token or with the password, and finds out which device the bot is.
async fn login(me: &Live<'_>) -> Step<bool> {
    let (client, api) = (me.given("client"), me.given("api"));
    let token: Value = me.field("_access_token").await?;
    if is_true(&token) {
        api.set("token", token).await?;
        let Err(error) = except(who_am_i(me, &client).await)? else {
            return Ok(true);
        };
        let (text, is_proxy) = shown(me, &error).await?;
        let text = format!(
            "Matrix: whoami failed — check MATRIX_ACCESS_TOKEN and MATRIX_HOMESERVER: {text}"
        );
        if is_proxy {
            tracing::error!("{text}");
        } else {
            log_error(me, MODULE, "error", &text, &error).await?;
        }
        return abort(me, &api).await;
    }
    let password: Value = me.field("_password").await?;
    let user: Value = me.field("_user_id").await?;
    if !is_true(&password) || !is_true(&user) {
        tracing::error!("Matrix: need MATRIX_ACCESS_TOKEN or MATRIX_USER_ID + MATRIX_PASSWORD");
        return abort(me, &api).await;
    }
    let enter = async {
        let device: Value = me.field("_device_id").await?;
        let named = json!({
            "identifier": user, "password": password, "device_name": "Hermes Agent",
            "device_id": is_true(&device).then_some(device),
        });
        let answer = client.make_named("login", (), named).await?;
        if let Some(answer) = answer
            && let Some(device) = answer.known_field::<Value>("device_id").await?
        {
            client.set("device_id", device).await?;
        }
        Step::Ok(())
    };
    if let Err(error) = except(enter.await)? {
        tracing::error!("Matrix: login failed — {}", shown(me, &error).await?.0);
        return abort(me, &api).await;
    }
    tracing::info!("Matrix: logged in as {}", str_of(&user));
    Ok(true)
}

/// Asks the server whose token this is, and for which device.
async fn who_am_i(me: &Live<'_>, client: &Live<'_>) -> Step<()> {
    let answer = client.part_of("whoami", ()).await?;
    let mut user: Value = answer.known_field("user_id").await?.unwrap_or_default();
    if !is_true(&user) {
        user = me.field("_user_id").await?;
    }
    if is_true(&user) {
        let user = str_of(&user);
        me.set("_user_id", &user).await?;
        let user = me
            .other(&format!("{HERE}UserID"))
            .part_of("", [user])
            .await?;
        client.set("mxid", user).await?;
    }
    let real: Option<Value> = answer.known_field("device_id").await?;
    let real = real.filter(is_true).map_or_default(|real| str_of(&real));
    let wanted: Value = me.field("_device_id").await?;
    let wanted = if is_true(&wanted) {
        str_of(&wanted)
    } else {
        String::new()
    };
    let is_other = !real.is_empty() && !wanted.is_empty() && real != wanted;
    if is_other {
        tracing::error!(
            "Matrix: MATRIX_DEVICE_ID={wanted} does not match the device this access token belongs to ({real}). A \
             token can only upload keys for its own device, so the configured value is being ignored. Unset \
             MATRIX_DEVICE_ID, or use a token issued for {wanted}."
        );
    }
    let device = if is_other || wanted.is_empty() {
        real
    } else {
        wanted
    };
    if !device.is_empty() {
        client.set("device_id", &device).await?;
    }
    let has_device = async || Step::Ok(is_true(&client.field("device_id").await?));
    let mxid: Value = client.field("mxid").await?;
    let mxid = str_of(&mxid);
    if !has_device().await?
        && let Err(error) = except(only_device(client, &mxid).await)?
    {
        tracing::warn!("Matrix: device list query failed: {}", error.text());
    }
    if !has_device().await? {
        tracing::warn!(
            "Matrix: device_id could not be resolved for {mxid}. Set MATRIX_DEVICE_ID for full key verification. E2EE \
             will proceed without server-side device key confirmation."
        );
        me.set("_device_id_unverified", true).await?;
    }
    let user: Value = me.field("_user_id").await?;
    let user = if is_true(&user) {
        str_of(&user)
    } else {
        "(unknown user)".to_owned()
    };
    let device = if device.is_empty() {
        device
    } else {
        format!(" (device {device})")
    };
    tracing::info!("Matrix: using access token for {user}{device}");
    Ok(())
}

/// The devices of the account of the bot, or only the one that it is.
async fn devices<'a>(client: &Live<'a>, only: &[&Live<'a>]) -> Step<Option<Live<'a>>> {
    let user = client.part("mxid").await?;
    let wanted = client.other("builtins:dict").part_of("", ()).await?;
    wanted.put("", &user, only).await?;
    let answer = client.part_of("query_keys", [wanted]).await?;
    let Some(all) = answer.child("device_keys").await? else {
        return Ok(None);
    };
    if !all.is_true().await? {
        return Ok(None);
    }
    let user: Value = client.function("builtins:str", [user]).await?;
    all.make("get", [user]).await
}

/// When the account has one device, the bot is this one.
async fn only_device(client: &Live<'_>, user: &str) -> Step<()> {
    let all = devices(client, &[]).await?;
    let all: Vec<Value> = match all {
        Some(all) => client.function("builtins:list", [all]).await?,
        None => Vec::new(),
    };
    match all.as_slice() {
        [device] => client.set("device_id", device).await?,
        [] => {
            tracing::warn!(
                "Matrix: no devices found for {user} — key verification will be skipped"
            );
        }
        _ => {}
    }
    Ok(())
}

/// The keys that the server has for this device.
async fn own_keys<'a>(client: &Live<'a>) -> Step<Option<Live<'a>>> {
    let device = client.part("device_id").await?;
    let Some(all) = devices(client, &[&device]).await? else {
        return Ok(None);
    };
    let device: Value = client.function("builtins:str", [device]).await?;
    all.make("get", [device]).await
}

/// The key with which a device signs, from what the server knows about the device.
async fn server_key(me: &Live<'_>, keys: &Live<'_>) -> Step<Value> {
    me.call("_extract_server_ed25519", [keys]).await
}

/// Whether the bot knows its device. Without it, there is nothing to look for on the server.
async fn knows_device(me: &Live<'_>, client: &Live<'_>) -> Step<bool> {
    Ok(is_true(&client.field("device_id").await?) && !me.is_on("_device_id_unverified").await?)
}

/// Whether the server took the new keys of the bot.
async fn check_after_upload(me: &Live<'_>, local: &Value) -> Step<bool> {
    let client = me.given("client");
    if !knows_device(me, &client).await? {
        tracing::warn!(
            "Matrix: skipping post-upload key verification — device_id not yet established"
        );
        return Ok(true);
    }
    let look = async {
        let keys = me.make("_query_own_device_keys", [&client]).await?;
        Step::Ok(match keys {
            Some(keys) if keys.is_true().await? => server_key(me, &keys).await? == *local,
            _ => true,
        })
    };
    match except(look.await)? {
        Ok(true) => Ok(true),
        Ok(false) => {
            let device: Value = client.field("device_id").await?;
            tracing::error!(
                "Matrix: device {} has immutable identity keys that don't match this installation. Generate a new \
                 access token with a fresh device.",
                str_of(&device)
            );
            Ok(false)
        }
        Err(error) => {
            let text = format!(
                "Matrix: post-upload key verification failed: {}",
                error.text()
            );
            log_error(me, MODULE, "error", &text, &error).await?;
            Ok(false)
        }
    }
}

/// Sends the keys of the bot again. `what` is the text for the log when the server refuses them.
async fn send_keys_again(me: &Live<'_>, local: &Value, what: &str) -> Step<bool> {
    let (client, machine) = (me.given("client"), me.given("olm"));
    if let Err(error) = except(machine.run("share_keys", ()).await)? {
        let text = what.replace("{}", &error.text());
        log_error(me, MODULE, "error", &text, &error).await?;
        return Ok(false);
    }
    me.call("_reverify_keys_after_upload", (client, local))
        .await
}

/// Whether the server has the keys of this device, or has them now. Without them nobody can write to the bot.
async fn check_keys(me: &Live<'_>) -> Step<bool> {
    let (client, machine) = (me.given("client"), me.given("olm"));
    if !knows_device(me, &client).await? {
        tracing::warn!("Matrix: skipping device key verification — device_id not yet established");
        return Ok(true);
    }
    let known = match except(me.make("_query_own_device_keys", [&client]).await)? {
        Ok(known) => known,
        Err(error) => {
            let why = error.text();
            let text =
                format!("Matrix: cannot verify device keys on server: {why} — refusing E2EE");
            log_error(me, MODULE, "error", &text, &error).await?;
            return Ok(false);
        }
    };
    let local: Value = machine
        .call("account.identity_keys.get", ["ed25519"])
        .await?;
    let known = match known {
        Some(known) if known.is_true().await? => known,
        _ => {
            tracing::warn!("Matrix: device keys missing from server — re-uploading");
            machine.set("account.shared", false).await?;
            let what = "Matrix: failed to re-upload device keys: {}";
            return send_keys_again(me, &local, what).await;
        }
    };
    if server_key(me, &known).await? == local {
        return Ok(true);
    }
    let device: Value = client.field("device_id").await?;
    let device = str_of(&device);
    if machine.is_on("account.shared").await? {
        let file: Value = me
            .function("builtins:str", [me.part("_crypto_db_path").await?])
            .await?;
        tracing::error!(
            "Matrix: server has different identity keys for device {device} — local crypto state is stale. Delete {} \
             and restart.",
            str_of(&file)
        );
        return Ok(false);
    }
    tracing::warn!("Matrix: server has stale keys for device {device} — attempting re-upload");
    let delete = async {
        let api = client.part("api").await?;
        let method = match api.child("Method").await? {
            Some(methods) => json!(methods.part("DELETE").await?),
            None => json!("DELETE"),
        };
        let place = format!("/_matrix/client/v3/devices/{device}");
        api.make("request", (method, place)).await
    };
    if except(delete.await)?.is_ok() {
        tracing::info!("Matrix: deleted stale device {device} from server");
    }
    let what = format!(
        "Matrix: cannot upload device keys for {device}: {{}}. Try generating a new access token to get a fresh device."
    );
    send_keys_again(me, &local, &what).await
}

/// Opens the keys of the bot with the key of its device. Hermes locked them with another one, when it did not know the
/// device then.
async fn use_new_key(me: &Live<'_>, account: &str, key: &str) -> Step<bool> {
    let (store, base) = (me.given("crypto_store"), me.given("crypto_db"));
    if except(store.make("get_account", ()).await)?.is_ok() {
        return Ok(true);
    }
    let class = me.other("mautrix.crypto.store.asyncpg:PgCryptoStore");
    for old in [format!("{account}:default"), account.to_owned()] {
        if old == key {
            continue;
        }
        let open = async {
            let named = json!({"account_id": account, "pickle_key": old, "db": base});
            let store = class.part_of_named("", (), named).await?;
            store.make("get_account", ()).await
        };
        let Ok(Some(found)) = except(open.await)? else {
            continue;
        };
        // The account goes last. It says that the work is done, so a work that stopped before starts again.
        let sessions = me.run("_repickle_crypto_sessions", (&base, account, &old, key));
        if let Err(error) = except(sessions.await)? {
            tracing::error!(
                "Matrix: pickle key migration failed while re-pickling sessions ({}) — leaving the account under the \
                 legacy key so the migration is retried on the next start.",
                error.text()
            );
            return Ok(false);
        }
        store.run("put_account", [found]).await?;
        tracing::info!(
            "Matrix: re-pickled crypto store account and sessions under the current pickle key (device ID was \
             configured after the account was created)"
        );
        return Ok(true);
    }
    tracing::error!(
        "Matrix: crypto store account exists but cannot be unpickled with the current or any legacy pickle key. If \
         MATRIX_DEVICE_ID was changed manually, restore its previous value."
    );
    Ok(false)
}

/// Locks the sessions of a table with the new key.
async fn write_again(
    base: &Live<'_>,
    table: &str,
    class: &Live<'_>,
    [account, old, new]: [&Value; 3],
) -> Step<()> {
    let question = format!("SELECT session_id, session FROM {table} WHERE account_id=$1");
    let rows = base.part_of("fetch", (question, account)).await?;
    for row in rows.items().await? {
        let Some(session) = row.make("__getitem__", ["session"]).await? else {
            continue;
        };
        let locked = base.other("builtins:bytes").part_of("", [session]).await?;
        if except(class.make("from_pickle", (&locked, new)).await)?.is_ok() {
            continue;
        }
        let name: Value = row.call("__getitem__", ["session_id"]).await?;
        let session = match except(class.part_of("from_pickle", (&locked, old)).await)? {
            Ok(session) => session,
            Err(error) => {
                tracing::warn!(
                    "Matrix: {table} row {} cannot be unpickled with the current or legacy key; leaving it in place, \
                     its sessions are unrecoverable: {}",
                    str_of(&name),
                    error.text()
                );
                continue;
            }
        };
        let change = format!("UPDATE {table} SET session=$1 WHERE account_id=$2 AND session_id=$3");
        let locked = session.part_of("pickle", [new]).await?;
        base.make("execute", (change, locked, account, name))
            .await?;
    }
    Ok(())
}

/// Gives the bot its keys for encrypted rooms. The answer is `false` when it must not connect.
async fn encrypt(me: &Live<'_>) -> Step<bool> {
    let api = me.given("api");
    let has_library = me.other(&format!("{HERE}_check_e2ee_deps"));
    if !has_library.says("", ()).await? {
        let install = me.other("pm.extras:ensure_and_bind");
        let args = (install, "matrix-e2ee", me.other("builtins:dict"), json!({}));
        me.other(&format!("{HERE}asyncio.to_thread"))
            .make("", args)
            .await?;
        if !has_library.says("", ()).await? {
            let hint = hint(me).await?;
            if !is_optional(me).await? {
                tracing::error!(
                    "Matrix: E2EE is required but dependencies are missing. {hint}. Refusing to connect — encrypted \
                     rooms would silently fail."
                );
                return abort(me, &api).await;
            }
            tracing::warn!(
                "Matrix: E2EE optional but dependencies are missing. Continuing without encrypted-room support. {hint}"
            );
            me.set("_encryption", false).await?;
        }
    }
    if !me.is_on("_encryption").await? {
        return Ok(true);
    }
    let mut phase = "import";
    match except(open_keys(me, &mut phase).await)? {
        Ok(is_good) => Ok(is_good),
        Err(error) => me.call("_e2ee_setup_failed", (phase, &error, api)).await,
    }
}

/// Opens the file with the keys, and gives its name too.
async fn open_file<'a>(
    me: &Live<'a>,
    folder: &Live<'a>,
    store: &Live<'a>,
    base: &Live<'a>,
) -> Step<(String, Live<'a>)> {
    let old = folder
        .part_of("__truediv__", ["crypto_store.pickle"])
        .await?;
    if old.says("exists", ()).await? {
        tracing::info!("Matrix: removing legacy crypto_store.pickle (migrated to SQLite)");
        old.run("unlink", ()).await?;
    }
    let file: Value = me
        .function("builtins:str", [me.part("_crypto_db_path").await?])
        .await?;
    let file = str_of(&file);
    let named = json!({"upgrade_table": store.part("upgrade_table").await?});
    let base = base
        .part_of_named("create", [format!("sqlite:///{file}")], named)
        .await?;
    base.run("start", ()).await?;
    me.set("_crypto_db", &base).await?;
    Ok((file, base))
}

async fn open_keys(me: &Live<'_>, phase: &mut &str) -> Step<bool> {
    let (client, api) = (me.given("client"), me.given("api"));
    let own = |name: &str| me.other(&format!("{HERE}{name}"));
    let library = async |module: &str, name: &str| {
        let import = me.other("importlib:import_module");
        match import.part_of("", [module]).await?.part(name).await {
            Err(error) if is_missing(me, &error).await? => {
                let text = format!("cannot import name '{name}' from '{module}'");
                Err(HermesError::new("builtins:ImportError", text))
            }
            found => found,
        }
    };
    let machine = library("mautrix.crypto", "OlmMachine").await?;
    let store = library("mautrix.crypto.store.asyncpg", "PgCryptoStore").await?;
    let base = library("mautrix.util.async_db", "Database").await?;
    let Some(folder) = me.child("_store_dir").await? else {
        let text = "Matrix E2EE store directory is not configured";
        return Err(HermesError::new("builtins:RuntimeError", text));
    };
    own("mkdir_under_hermes_home").run("", [&folder]).await?;
    *phase = "create";
    let (file, base) = open_file(me, &folder, &store, &base).await?;
    let user: Value = me.field("_user_id").await?;
    let account = if is_true(&user) {
        str_of(&user)
    } else {
        "hermes".to_owned()
    };
    // The device that the server named, and not the one of the settings. Else nobody finds the keys again.
    let device: Value = client.field("device_id").await?;
    let wanted: Value = me.field("_device_id").await?;
    let place = [&device, &wanted].into_iter().find(|place| is_true(place));
    let key = format!(
        "{account}:{}",
        place.map_or_else(|| "default".to_owned(), str_of)
    );
    let named = json!({"account_id": account, "pickle_key": key, "db": base});
    let store = store.part_of_named("", (), named).await?;
    store.run("open", ()).await?;
    let mut is_new = false;
    if is_true(&device) {
        is_new = me
            .says("_reset_crypto_store_if_device_changed", (&store, &device))
            .await?;
        store.run("put_device_id", [&device]).await?;
    }
    if !is_new
        && !me
            .says(
                "_migrate_legacy_crypto_pickle",
                (&store, &base, &account, &key),
            )
            .await?
    {
        tracing::warn!("Matrix: crypto pickle migration failed — E2EE may not work correctly");
    }
    let rooms = me.other("plugins.platforms.matrix.adapter_crypto:_CryptoStateStore");
    let args = (
        me.given("state_store"),
        me.part("_joined_rooms").await?,
        &client,
    );
    let rooms = rooms.part_of("", args).await?;
    let machine = machine.part_of("", (&client, &store, rooms)).await?;
    for limit in ["share_keys_min_trust", "send_keys_min_trust"] {
        machine.set(limit, own("TrustState.UNVERIFIED")).await?;
    }
    machine.run("load", ()).await?;
    if !me
        .says("_verify_device_keys_on_server", (&client, &machine))
        .await?
    {
        return me.call("_abort_connect", (api, base)).await;
    }
    if let Err(error) = except(machine.run("share_keys", ()).await)? {
        let text = error.text();
        if text.contains("already exists") {
            tracing::error!(
                "Matrix: device {} has stale one-time keys on the server signed with a previous identity key. Delete \
                 the device from the homeserver and restart, or generate a new access token to get a fresh device ID.",
                str_of(&device)
            );
            return me.call("_abort_connect", (api, base)).await;
        }
        tracing::warn!("Matrix: share_keys() warning during startup: {text}");
    }
    me.run("_verify_or_bootstrap_cross_signing", (&machine, &client))
        .await?;
    client.set("crypto", machine).await?;
    let device = if is_true(&device) {
        format!(", device_id={}", str_of(&device))
    } else {
        String::new()
    };
    tracing::info!("Matrix: E2EE enabled (store: {file}{device})");
    Ok(true)
}

/// Shows the other devices that this one is really of the bot: with the key of its owner, or with a new one.
async fn prove_device(machine: &Live<'_>) -> Step<()> {
    let own = |name: &str| machine.other(&format!("{HERE}{name}"));
    let key = own("_scoped_recovery_key").part_of("", ()).await?;
    if key.is_true().await? {
        match except(machine.make("verify_with_recovery_key", [key]).await)? {
            Ok(_) => tracing::info!("Matrix: cross-signing verified via recovery key"),
            Err(error) => {
                tracing::warn!("Matrix: recovery key verification failed: {}", error.text());
            }
        }
        return Ok(());
    }
    match except(machine.make("get_own_cross_signing_public_keys", ()).await)? {
        Ok(Some(_)) => return Ok(()),
        Ok(None) => {}
        Err(error) => {
            tracing::warn!("Matrix: cross-signing key lookup failed: {}", error.text());
        }
    }
    let target = own("_get_matrix_recovery_key_output_target")
        .part_of("", ())
        .await?;
    let why: String = target.value(1).await?;
    if !why.is_empty() {
        let why = match why.as_str() {
            "not_configured" => "is not configured. Configure MATRIX_RECOVERY_KEY from your Matrix client or set \
                                 MATRIX_RECOVERY_KEY_OUTPUT_FILE to write a new recovery key once with mode 0600."
                .to_owned(),
            "exists" => "already exists and will not be overwritten.".to_owned(),
            why => format!("is not usable: {why}"),
        };
        tracing::warn!(
            "Matrix: cross-signing keys are missing, but automatic bootstrap is skipped because \
             MATRIX_RECOVERY_KEY_OUTPUT_FILE {why}"
        );
        return Ok(());
    }
    let make = async {
        let key = machine.part_of("generate_recovery_key", ()).await?;
        let user = machine.given("client").part("mxid").await?;
        let user: Value = machine.function("builtins:str", [user]).await?;
        own("_handle_generated_matrix_recovery_key")
            .run("", (user, key))
            .await
    };
    if let Err(error) = except(make.await)? {
        tracing::warn!(
            "Matrix: cross-signing bootstrap failed (non-fatal — Element will show 'not verified by its owner'): {}",
            error.text()
        );
    }
    Ok(())
}

/// The first answer of the server has all rooms, or what came while the bot was off.
async fn first_sync(me: &Live<'_>) -> Step<()> {
    let client = me.given("client");
    let work = async {
        let named = json!({
            "store_dir": me.child("_store_dir").await?,
            "user_id": me.field::<Value>("_user_id").await?,
            "startup_ts": me.field::<Value>("_startup_ts").await?,
            "joined_rooms": me.part("_joined_rooms").await?,
        });
        let data = me
            .make_named("_catch_up.initial_sync", [&client], named)
            .await?;
        if let Some(data) = &data
            && data.is_one_of(&["builtins:dict"]).await?
        {
            me.run_named("_absorb_sync", (&client, data), json!({"initial": true}))
                .await?;
            let is_encrypted = me.is_on("_encryption").await?;
            return me
                .run("_catch_up.report_initial_sync", [is_encrypted])
                .await;
        }
        let kind: String = match data {
            Some(data) => {
                let kind = data.other("builtins:type").part_of("", [&data]).await?;
                kind.field("__name__").await?
            }
            None => class_name(&Value::Null).into(),
        };
        tracing::warn!("Matrix: initial sync returned unexpected type {kind}");
        Ok(())
    };
    let Err(error) = except(work.await)? else {
        return Ok(());
    };
    if is_a(me, &error, &[&format!("{HERE}CatchUpRateLimited")]).await? {
        return Err(error);
    }
    tracing::warn!("Matrix: initial sync error: {}", shown(me, &error).await?.0);
    Ok(())
}

/// Asks the server for news until the bot ends.
async fn ask_for_news(me: &Live<'_>) -> Step<()> {
    let client = me.part("_client").await?;
    let mut next: Value = client.call("sync_store.get_next_batch", ()).await?;
    while !me.is_on("_closing").await? {
        let round = async {
            // The server answers after 30 seconds at the latest. A line that hangs gives no answer at all.
            let named = json!({"since": next, "timeout": 30_000});
            let ask = client.later_named("sync", (), named).await?;
            let wait = me.other(&format!("{HERE}asyncio.wait_for"));
            let data = wait.make_named("", [ask], json!({"timeout": 45.0})).await?;
            let Some(data) = data else { return Ok(None) };
            if !data.is_one_of(&["builtins:dict"]).await? {
                return Ok(None);
            }
            let next: Value = me.call("_absorb_sync", (&client, data)).await?;
            me.run("_catch_up.flush_backlog", ()).await?;
            // The new tasks for invitations start here.
            me.function::<()>(&format!("{HERE}asyncio.sleep"), [0])
                .await?;
            Step::Ok(Some(next))
        };
        let error = match round.await {
            Ok(new) => {
                next = new.filter(is_true).unwrap_or(next);
                continue;
            }
            Err(error) if error.is_cancel() => return Ok(()),
            Err(error) => error,
        };
        if me.is_on("_closing").await? {
            return Ok(());
        }
        let is_for_good = me.other(&format!("{HERE}_is_permanent_matrix_auth_error"));
        let is_for_good = is_for_good.says("", [&error]).await?;
        let (text, _) = shown(me, &error).await?;
        if is_for_good {
            tracing::error!("Matrix: permanent auth error, stopping sync: {text}");
            return Ok(());
        }
        tracing::warn!("Matrix: sync error: {text} — retrying in 5s");
        me.function::<()>(&format!("{HERE}asyncio.sleep"), [5])
            .await?;
    }
    Ok(())
}

/// Gives an answer of the server to the functions for its events, and waits for them.
async fn give_news(me: &Live<'_>) -> Step<()> {
    let Some(client) = me.child("_client").await? else {
        return Ok(());
    };
    if !client.is_true().await? || client.method("handle_sync").await?.is_none() {
        return Ok(());
    }
    let Some(tasks) = client.make("handle_sync", [me.given("sync_data")]).await? else {
        return Ok(());
    };
    let tasks = tasks.items().await?;
    if tasks.is_empty() {
        return Ok(());
    }
    // An error of one function must not stop the others.
    let wait = me.other(&format!("{HERE}asyncio.gather"));
    let done = wait
        .part_of_named("", tasks, json!({"return_exceptions": true}))
        .await?;
    for result in done.items().await? {
        if result.is_one_of(&["builtins:Exception"]).await? {
            let text: Value = me.function("builtins:str", [result]).await?;
            tracing::warn!(
                "Matrix: event handler failed during sync dispatch: {}",
                str_of(&text)
            );
        }
    }
    Ok(())
}
