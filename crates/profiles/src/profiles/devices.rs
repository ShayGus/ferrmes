//! The computer of the person. Hermes Desktop lets the agent of a local chat run programs there. This is the list of
//! the chats that have such a computer.
//!
//! Only a chat on this computer can have one. A chat of an app, such as Telegram, never gets it, and also not a chat
//! that this gateway does not know. When it is not sure, the answer is no.

use serde_json::{Value, json};

use crate::{
    access::{
        ask::{Done, things},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::{is_true, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Truth, Tuple, members},
    },
    turn::tools::{attributes, given, inside, or_nothing, set_all, tell},
};

macro_rules! bridge {
    ($name:literal) => {
        concat!("gateway.user_device_bridge:", $name)
    };
}

const LOCK: &str = bridge!("_lock");
const ROUTES: &str = bridge!("_routes");
const DECLARED: &str = "user_device";
const TURN_ROUTE: &str = "_user_device_route";

pub(super) const RULES: &[Rule] = &[
    flow!(bridge!("SessionDeviceRoute.__init__"), |call| async {
        let this = Live::argument(call, "self");
        let rows = [
            ("authority", given("authority")),
            ("session_id", given("session_id")),
            ("descriptor", made("builtins:dict", &[given("descriptor")])),
            ("transport", given("transport")),
            ("grants", made(bridge!("GrantBook"), &NONE)),
            ("withdrawn", false.into()),
            // The whole computer is off, and not only this agent.
            ("device_off", false.into()),
        ];
        set_all(&this, &rows).await
    }),
    flow!(bridge!("SessionDeviceRoute.withdraw"), |call| async {
        let this = Live::argument(call, "self");
        set_all(
            &this,
            &[
                ("withdrawn", true.into()),
                ("device_off", given("device_off")),
            ],
        )
        .await?;
        tell(&this, "grants.drop", ()).await
    }),
    flow!(bridge!("SessionDeviceRoute.redeclare"), |call| async {
        let this = Live::argument(call, "self");
        if is_true(&this.field("withdrawn").await?) {
            this.set("withdrawn", false).await?;
            tell(&this, "grants.drop", ()).await?;
        }
        let facts = made("builtins:dict", &[given("descriptor")]);
        set_all(
            &this,
            &[("transport", given("transport")), ("descriptor", facts)],
        )
        .await
    }),
    flow!(bridge!("SessionDeviceRoute.connected"), |call| async {
        is_connected(&Live::argument(call, "self")).await
    }),
    flow!(bridge!("SessionDeviceRoute.request"), |call| async {
        request(&Live::argument(call, "self")).await
    }),
    flow!(bridge!("_key"), |call| async {
        key(&Live::argument(call, "authority"), &given("session_id")).await
    }),
    flow!(bridge!("_draining"), |call| async {
        let near = Live::name(call, bridge!("_owner_draining"));
        let ends: Value = near.call("get", ()).await?;
        if is_true(&ends) {
            return Ok(ends);
        }
        let Some(owner) = Live::optional(call, "authority") else {
            return Ok(false.into());
        };
        let ends = owner.known_field::<Value>("runner._draining").await?;
        Ok(ends.as_ref().is_some_and(is_true).into())
    }),
    flow!(
        bridge!("declare"),
        |call, device: Option<Dictionary>| async {
            declare(&Live::argument(call, "transport"), device.as_ref()).await
        }
    ),
    flow!(bridge!("_is_local_source"), |call| async {
        let Some(source) = Live::optional(call, "source") else {
            return Ok(false.into());
        };
        let local = Object::name(bridge!("Platform.LOCAL"));
        source
            .function::<Value>("operator:eq", (inside(&source, "platform"), local))
            .await
    }),
    flow!(bridge!("_allows_user_device"), |call| async {
        let owner = Live::argument(call, "authority");
        let [is_open] = attributes(&owner, ["allows_unregistered_local_device"]).await?;
        if is_true(&is_open) {
            return Ok(true.into());
        }
        let source = match owner.make("sessions.get", [given("session_id")]).await? {
            Some(chat) => chat.child("source").await?,
            None => None,
        };
        owner
            .function::<Value>(bridge!("_is_local_source"), [source])
            .await
    }),
    flow!(bridge!("release_if_not_local"), |call| async {
        let owner = Live::argument(call, "authority");
        let is_local = bridge!("_is_local_source");
        if owner
            .function::<Truth>(is_local, [given("source")])
            .await?
            .0
        {
            return Ok(());
        }
        release(&owner, given("session_id")).await
    }),
    flow!(
        bridge!("withdraw_only"),
        |call, device: Option<Dictionary>| async {
            withdraw_only(&Live::argument(call, "transport"), device.as_ref()).await
        }
    ),
    flow!(bridge!("_is_off"), |call, device: Dictionary| async {
        is_off(&device, &Live::argument(call, "authority")).await
    }),
    flow!(bridge!("note_connection"), |call| async {
        note(&Live::argument(call, "authority")).await
    }),
    flow!(bridge!("session_route"), |call| async {
        route_of(&Live::argument(call, "authority")).await
    }),
    flow!(bridge!("release_session_devices"), |call| async {
        let owner = Live::argument(call, "authority");
        let mut released = Vec::new();
        let ids: Vec<Value> = owner
            .function("builtins:list", [given("session_ids")])
            .await?;
        let take = async {
            for id in ids {
                let key = key_of(&owner, &id).await?;
                released.extend(owner.other(ROUTES).make("pop", (key, Value::Null)).await?);
            }
            Ok(())
        };
        owner.other(LOCK).hold("", take).await?;
        for route in released {
            // A terminal that still holds the route gets a refusal at once.
            tell(&route, "withdraw", ()).await?;
            owner
                .function::<()>(bridge!("forget_route"), [route])
                .await?;
        }
        Ok::<_, HermesError>(())
    }),
    flow!(bridge!("_owner"), |call| async {
        Live::argument(call, "turn").child("_approval_owner").await
    }),
    flow!(bridge!("_turn_route"), |call| async {
        let turn = Live::argument(call, "turn");
        if !turn
            .function::<bool>("builtins:hasattr", (&turn, TURN_ROUTE))
            .await?
        {
            turn.set(TURN_ROUTE, own_route(&turn).await?).await?;
        }
        turn.child(TURN_ROUTE).await
    }),
    flow!(bridge!("turn_device"), |call| async {
        let turn = Live::argument(call, "turn");
        let Some(route) = turn.made_by(bridge!("_turn_route"), [&turn]).await? else {
            return Ok(None);
        };
        route.child("descriptor").await
    }),
    Rule::plain(bridge!("turn_device_fingerprint"), &[], |_| {
        let device = made(bridge!("turn_device"), &[given("turn")]);
        Some(made(bridge!("device_fingerprint"), &[device]).into())
    }),
    flow!(bridge!("bind_turn"), |call| async {
        bind(&Live::argument(call, "turn")).await
    }),
    flow!(bridge!("_device_id"), |call| async {
        device_id(Live::optional(call, "route").as_ref()).await
    }),
    Rule::plain(bridge!("release_turn"), &[], |_| {
        Some(made(bridge!("unbind_turn_route"), &[given("token")]).into())
    }),
];

/// Whether the connection of the route is open and still offers the same computer.
async fn is_connected(route: &Live<'_>) -> Done<bool> {
    if is_true(&route.field("withdrawn").await?) {
        return Ok(false);
    }
    let Some(connection) = route.child("transport").await? else {
        return Ok(false);
    };
    let [is_closed] = attributes(&connection, ["closed"]).await?;
    if is_true(&is_closed) {
        return Ok(false);
    }
    let Some(offered) = declared(&connection).await? else {
        return Ok(false);
    };
    let facts: Dictionary = route.field("descriptor").await?;
    Ok(offered.value("device_id") == facts.value("device_id"))
}

/// What the program behind a connection said about its computer.
async fn declared(connection: &Live<'_>) -> Done<Option<Dictionary>> {
    let [device] = attributes(connection, [DECLARED]).await?;
    Ok(Dictionary::of(&device))
}

/// The computer did not do the work.
async fn refusal(near: &Live<'_>, code: Value, text: &str) -> Done<HermesError> {
    const CLASS: &str = "tools.user_device.routes:DeviceRequestError";
    let error = near.other(CLASS).part_of("", (code, text)).await?;
    Ok(HermesError::made(CLASS, &error))
}

const AWAY: &str = "the Hermes Desktop app is not connected";

/// Asks the computer of the person to do something, for example to run a program.
async fn request(route: &Live<'_>) -> Done<Value> {
    let owner = route.part("authority").await?;
    let id: Value = route.field("session_id").await?;
    let chat = owner.make("sessions.get", [&id]).await?;
    if chat.is_some() && !allows(&owner, json!(&id)).await? {
        release(&owner, id).await?;
        let text = "Execution on this computer is only available in local chats";
        return Err(refusal(route, 0.into(), text).await?);
    }
    if is_true(&route.field("withdrawn").await?) {
        let text = "the user turned off Execution on this computer";
        return Err(refusal(route, 0.into(), text).await?);
    }
    let Some(chat) = chat else {
        return Err(refusal(route, 0.into(), AWAY).await?);
    };
    if !route.call::<Truth>("connected", ()).await?.0 {
        return Err(refusal(route, 0.into(), AWAY).await?);
    }
    // The app looks at the settings of this agent, and not at those of the agent that the person sees now.
    let label = made(bridge!("_profile_label"), &[inside(&owner, "profile_id")]);
    let params = made("builtins:dict", &[given("params")]);
    let params = made("operator:or_", &(params, json!({"profile": label})));
    let args = (inside(&chat, "event_stream"), &id, given("method"), params);
    let named = json!({
        "target": inside(route, "transport"), "cancelled": given("cancelled"), "timeout": given("timeout"),
    });
    let ask = route.other(bridge!("ask_transport"));
    let answer = ask.part_of_named("", args, named).await?;
    if let Some(error) = answer.value::<Option<Dictionary>>(1).await? {
        let code = Some(error.value("code")).filter(|code| code.is_i64() || code.is_boolean());
        let text = error
            .some("message")
            .map_or_else(|| "refused".to_owned(), str_of);
        return Err(refusal(route, code.unwrap_or_else(|| 0.into()), &text).await?);
    }
    let is_answer = match answer.item(0).await? {
        Some(result) => result.is_one_of(&["builtins:dict"]).await?,
        None => false,
    };
    if is_answer {
        return Ok(made("operator:getitem", &(&answer, 0)));
    }
    let is_there = route.call::<Truth>("connected", ()).await?.0;
    let text = if is_there {
        "the Hermes Desktop app did not answer"
    } else {
        AWAY
    };
    Err(refusal(route, 0.into(), text).await?)
}

/// The name of a chat in the list: its profile and its id.
async fn key_of(owner: &Live<'_>, id: &Value) -> Done<Tuple<(String, String)>> {
    owner.function(bridge!("_key"), (owner, id)).await
}

async fn key(owner: &Live<'_>, id: &Value) -> Done<Value> {
    let profile = made("builtins:str", &[inside(owner, "profile_id")]);
    Ok(json!(Tuple {
        items: (profile, made("builtins:str", &[id]))
    }))
}

async fn allows(owner: &Live<'_>, id: Value) -> Done<bool> {
    owner
        .function::<Truth>(bridge!("_allows_user_device"), (owner, id))
        .await
        .map(|yes| yes.0)
}

/// Takes the computer away from a chat.
async fn release(owner: &Live<'_>, id: Value) -> Done<()> {
    owner
        .function(bridge!("release_session_devices"), (owner, [id]))
        .await
}

async fn is_draining(near: &Live<'_>, args: &[&Live<'_>]) -> Done<bool> {
    near.function::<Truth>(bridge!("_draining"), args)
        .await
        .map(|yes| yes.0)
}

/// Whether the computer is off for the agent of this profile.
async fn is_off(device: &Dictionary, owner: &Live<'_>) -> Done<bool> {
    if device.named("mode") == Some(&"off".into()) {
        return Ok(true);
    }
    let profile = [inside(owner, "profile_id")];
    let profile: Value = owner.function(bridge!("_profile_label"), profile).await?;
    let off = device.some("off_profiles").and_then(members);
    Ok(off.is_some_and(|off| off.contains(&profile)))
}

/// What the new message about a computer says.
struct News<'a> {
    device: Option<&'a Dictionary>,
    id: Value,
    connection: Value,
    is_all_off: bool,
}

impl<'a> News<'a> {
    fn of(device: Option<&'a Dictionary>) -> Self {
        let device = device.filter(|device| !device.0.is_empty());
        let connection = device.and_then(|device| device.named("connection_id"));
        Self {
            device,
            id: device
                .map(|device| device.value("device_id"))
                .unwrap_or_default(),
            connection: connection
                .cloned()
                .unwrap_or_else(|| device.map_or(Value::Null, |_| "".into())),
            is_all_off: device.is_none_or(|device| device.named("mode") == Some(&"off".into())),
        }
    }

    /// Whether the route has the same computer, and whether it also has the same saved connection.
    fn is_about(&self, facts: &Dictionary) -> (bool, bool) {
        let is_same = !self.id.is_null() && facts.value("device_id") == self.id;
        let connection = facts
            .named("connection_id")
            .cloned()
            .unwrap_or_else(|| "".into());
        (is_same, is_same && connection == self.connection)
    }
}

/// A program tells that it has a computer for the agent, or that it has none any more. All chats with this computer
/// follow. A gateway that ends only takes computers away.
async fn declare(connection: &Live<'_>, device: Option<&Dictionary>) -> Done<()> {
    if is_draining(connection, &[]).await? {
        return connection
            .function(bridge!("withdraw_only"), (connection, given("device")))
            .await;
    }
    let news = News::of(device);
    let copy = news
        .device
        .map(|_| made("builtins:dict", &[given("device")]));
    connection.set(DECLARED, copy).await?;
    let routes = connection.other(ROUTES);
    connection
        .other(LOCK)
        .hold("", declare_all(connection, &routes, &news))
        .await
}

async fn declare_all(connection: &Live<'_>, routes: &Live<'_>, news: &News<'_>) -> Done<()> {
    let keys: Vec<Value> = routes.function("builtins:list", [routes]).await?;
    for key in keys {
        let route = routes.part_of("__getitem__", [&key]).await?;
        let is_mine = is_on(&route, connection).await?;
        let (is_same, is_own) = news.is_about(&route.field("descriptor").await?);
        let Some(device) = news.device.filter(|_| !news.is_all_off) else {
            if is_mine || is_same {
                route
                    .call_named::<()>("withdraw", (), json!({"device_off": true}))
                    .await?;
            }
            continue;
        };
        let owner = route.part("authority").await?;
        if is_off(device, &owner).await? {
            if is_own {
                tell(&route, "withdraw", ()).await?;
            }
            continue;
        }
        // A route that works stays on its connection. Two windows each keep their own chats.
        let [is_away, was_all_off] = attributes(&route, ["withdrawn", "device_off"]).await?;
        let comes_back = is_true(&is_away) && (is_own || (is_same && is_true(&was_all_off)));
        if !is_mine && !comes_back {
            continue;
        }
        if is_same {
            // The app forgets only the rights of the agent that changed. A route that cannot name its agent forgets all.
            if !is_true(&route.field("names_owner").await?) {
                tell(&route, "grants.drop", ()).await?;
            }
            tell(&route, "redeclare", (given("device"), connection)).await?;
        } else {
            let class = route.other("builtins:type").part_of("", [&route]).await?;
            let new = (
                &owner,
                inside(&route, "session_id"),
                given("device"),
                connection,
            );
            routes.put("", &key, class.make("", new).await?).await?;
        }
    }
    Ok(())
}

/// Whether the route has this connection.
async fn is_on(route: &Live<'_>, connection: &Live<'_>) -> Done<bool> {
    match route.child("transport").await? {
        Some(own) => own.same(connection).await,
        None => Ok(false),
    }
}

/// The same for a gateway that ends: it takes computers away and gives none. The next gateway gets the whole message.
async fn withdraw_only(connection: &Live<'_>, device: Option<&Dictionary>) -> Done<()> {
    let news = News::of(device);
    if let Some(own) = declared(connection).await? {
        if news.is_all_off {
            let copy = news
                .device
                .map(|_| made("builtins:dict", &[given("device")]));
            connection.set(DECLARED, copy).await?;
        } else if let Some(device) = news.device
            && own.value("device_id") == news.id
            && own.named("mode") != Some(&"off".into())
        {
            let list = |of: &Dictionary| {
                of.some("off_profiles")
                    .and_then(members)
                    .cloned()
                    .unwrap_or_default()
            };
            let mut off = list(&own);
            let more: Vec<_> = list(device)
                .into_iter()
                .filter(|name| !off.contains(name))
                .collect();
            if !more.is_empty() {
                off.extend(more);
                let mut own = own;
                own.put("off_profiles", off);
                connection.set(DECLARED, own).await?;
            }
        }
    }
    let take = async {
        let routes = made("operator:call", &[Object::name(bridge!("_routes.values"))]);
        for route in things(connection, routes).await? {
            let (is_same, is_own) = news.is_about(&route.field("descriptor").await?);
            let Some(device) = news.device.filter(|_| !news.is_all_off) else {
                if is_same || is_on(&route, connection).await? {
                    route
                        .call_named::<()>("withdraw", (), json!({"device_off": true}))
                        .await?;
                }
                continue;
            };
            if is_own
                && !is_true(&route.field("withdrawn").await?)
                && is_off(device, &route.part("authority").await?).await?
            {
                tell(&route, "withdraw", ()).await?; // the person turned one agent off
            }
        }
        Ok(())
    };
    connection.other(LOCK).hold("", take).await
}

/// A program with a computer opened a chat or wrote in it. The chat gets this computer.
async fn note(owner: &Live<'_>) -> Done<()> {
    let connection = owner.given("transport");
    let id = given("session_id");
    let Some(device) = declared(&connection).await? else {
        return Ok(());
    };
    if !allows(owner, id.clone()).await? {
        return Ok(());
    }
    let key = key_of(owner, &id).await?;
    let is_ending = is_draining(owner, &[owner]).await?;
    let is_all_off = json!({"device_off": device.named("mode") == Some(&"off".into())});
    let facts = inside(&connection, DECLARED);
    let routes = owner.other(ROUTES);
    let work = async {
        let route = routes.make("get", [&key]).await?;
        if let Some(route) = route {
            let known: Dictionary = route.field("descriptor").await?;
            if known.value("device_id") == device.value("device_id") {
                let is_off = is_off(&device, owner).await?;
                if is_ending {
                    if is_off && !is_true(&route.field("withdrawn").await?) {
                        route.call_named::<()>("withdraw", (), is_all_off).await?;
                    }
                } else if is_off {
                    // The chat keeps the computer, but cannot use it. From now on this connection says when it is on.
                    route.set("transport", &connection).await?;
                    let name = device
                        .named("connection_id")
                        .cloned()
                        .unwrap_or_else(|| "".into());
                    let mut known = known;
                    known.put("connection_id", name);
                    route.set("descriptor", known).await?;
                    route.call_named::<()>("withdraw", (), is_all_off).await?;
                } else {
                    tell(&route, "redeclare", (facts, &connection)).await?;
                }
                return Ok(());
            }
        }
        // A chat that never had this computer does not get it while it is off, and not from a gateway that ends.
        if is_ending || is_off(&device, owner).await? {
            return Ok(());
        }
        let id = made("builtins:str", &[&id]);
        let route = owner
            .given("route_type")
            .part_of("", (owner, id, facts, &connection))
            .await?;
        routes.put("", &key, route).await
    };
    owner.other(LOCK).hold("", work).await
}

/// The computer of a chat. A chat without one takes the computer of a program that looks at the chat now.
async fn route_of<'a>(owner: &Live<'a>) -> Done<Option<Live<'a>>> {
    let id = given("session_id");
    if !allows(owner, id.clone()).await? {
        // The chat moved to an app, for example with `/handoff`.
        release(owner, id).await?;
        return Ok(None);
    }
    let find = async || {
        let key = key_of(owner, &id).await?;
        let routes = owner.other(ROUTES);
        owner
            .other(LOCK)
            .hold("", async { routes.make("get", [&key]).await })
            .await
    };
    if let Some(route) = find().await? {
        return Ok(Some(route));
    }
    let stream = match owner.make("sessions.get", [&id]).await? {
        Some(chat) => chat.child("event_stream").await?,
        None => None,
    };
    let Some(stream) = stream else {
        return Ok(None);
    };
    let connections = made("operator:call", &[inside(&stream, "fanout.transports")]);
    for connection in things(owner, made("builtins:reversed", &[connections])).await? {
        if let Some(device) = declared(&connection).await?
            && !is_off(&device, owner).await?
        {
            owner
                .function::<()>(bridge!("note_connection"), (owner, &id, &connection))
                .await?;
            return find().await;
        }
    }
    Ok(None)
}

/// The computer of the chat of a turn.
async fn own_route<'a>(turn: &Live<'a>) -> Done<Option<Live<'a>>> {
    let Some(owner) = turn.made_by(bridge!("_owner"), [turn]).await? else {
        return Ok(None);
    };
    turn.made_by(
        bridge!("session_route"),
        (owner.item(0).await?, owner.item(1).await?),
    )
    .await
}

/// The programs of this turn run on the computer of the chat. When another computer took the chat after the start of
/// the agent, the turn gets none, because the agent knows only the first one.
async fn bind<'a>(turn: &Live<'a>) -> Done<Option<Live<'a>>> {
    let route = own_route(turn).await?;
    let task: Option<Value> = turn.known_field("_ctx.session_id").await?;
    let mut task = task.as_ref().map(or_nothing).unwrap_or_default();
    if task.is_empty()
        && let Some(owner) = turn.made_by(bridge!("_owner"), [turn]).await?
    {
        task = or_nothing(&owner.value(1).await?);
    }
    let Some(route) = route.filter(|_| !task.is_empty()) else {
        return Ok(None);
    };
    if turn
        .function::<bool>("builtins:hasattr", (turn, TURN_ROUTE))
        .await?
    {
        let first = turn.child(TURN_ROUTE).await?;
        if device_id(first.as_ref()).await? != device_id(Some(&route)).await? {
            return Ok(None);
        }
    }
    turn.made_by(bridge!("bind_turn_route"), (task, route))
        .await
}

async fn device_id(route: Option<&Live<'_>>) -> Done<Value> {
    match route {
        Some(route) => route.call("descriptor.get", ["device_id"]).await,
        None => Ok(Value::Null),
    }
}
